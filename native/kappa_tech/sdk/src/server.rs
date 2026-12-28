//! The Kappa Server: a rack three blocks tall that keeps Kappa Cells on its four shelves, behind
//! glass. Its power is its cells' own: what goes in fills them in order and what comes out empties
//! them, each at its cell's rate, so more cells move more.
//!
//! Racks side by side that face the same way join as one server: the walls between them go, their
//! power is one store reached from any side of any of their blocks, and the screen goes from rack to
//! rack. Each holds 20 cells, and every fifth rack 10 more.
//!
//! The lowest block (`kappa_server`) has the block entity and the cells; the two over it are
//! `kappa_server_upper`. The blocks' look is `art/server.py`'s; the cells are drawn here.

use std::collections::{HashMap, HashSet};
use std::sync::{LazyLock, Mutex};

use mod_api::{
    BlockEntityPart, BlockEntityRef, BlockEntityRenderBoundingBoxEvent, BlockEntitySubmitEvent, BlockEntityTickEvent,
    BlockEntityTicksEvent, BlockEntityUpdateTagEvent, BlockPart, BlockState, BlockUpdateFlags, ClientHost, Compound,
    CubeFace, Direction, Hand, Host, HostBlockStates, HostTransaction, ItemResource, ItemStack, LevelHost, LevelRef, LevelTicksHost,
    ModContainer, Screen, ScreenDrawEvent, ScreenEvent, ServerHost, SoundSource, StateForPlacementEvent, Tag,
    UpdateShapeEvent,
};

use crate::cell::{self, Tier};
use crate::gui_kit::{self, Gui, Slot};

pub const SERVER: &str = "kappa_tech:kappa_server";
pub const UPPER: &str = "kappa_tech:kappa_server_upper";
/// The cells a rack holds, and those every fifth rack holds besides.
pub const SLOTS: usize = 20;
pub const BONUS: usize = 10;
pub const BONUS_EVERY: usize = 5;
/// The most racks that join.
pub const MAX_RACKS: usize = 100;

const LOOK: &str = "cells";

// ---- Racks beside one another ----

/// The way to the rack on the left, as seen from the front of one facing `facing`.
pub fn left_of(facing: &str) -> [i32; 3] {
    match facing {
        "east" => [0, 0, 1],
        "south" => [-1, 0, 0],
        "west" => [0, 0, -1],
        _ => [1, 0, 0],
    }
}

fn add(p: [i32; 3], d: [i32; 3], n: i32) -> [i32; 3] {
    [p[0] + d[0] * n, p[1] + d[1] * n, p[2] + d[2] * n]
}

/// The racks joined with the one at `pos`, left to right, and which it is. `facing_at` gives the way
/// the rack at a place faces, if one stands there.
pub fn joined(pos: [i32; 3], facing_at: &mut dyn FnMut([i32; 3]) -> Option<String>) -> Option<(Vec<[i32; 3]>, usize)> {
    let facing = facing_at(pos)?;
    let d = left_of(&facing);
    let mut reach = |way: i32, room: usize| {
        (1..=room as i32).take_while(|n| facing_at(add(pos, d, way * n)).as_deref() == Some(facing.as_str())).count()
    };
    let left = reach(1, MAX_RACKS - 1);
    let right = reach(-1, MAX_RACKS - 1 - left);
    Some(((0..=left + right).map(|i| add(pos, d, left as i32 - i as i32)).collect(), left))
}

/// How many cells the rack at `index` (from the left) holds.
pub fn slots_at(index: usize) -> usize {
    if index % BONUS_EVERY == BONUS_EVERY - 1 { SLOTS + BONUS } else { SLOTS }
}

/// How many cells `racks` joined racks hold.
pub fn slots_of(racks: usize) -> usize {
    racks * SLOTS + racks / BONUS_EVERY * BONUS
}

fn facing_at(host: &dyn ServerHost, level: LevelRef, pos: [i32; 3]) -> Option<String> {
    if level.block(host, pos)?.id(host) != SERVER {
        return None;
    }
    level.block_property(host, pos, "facing")
}

fn group(host: &dyn ServerHost, level: LevelRef, pos: [i32; 3]) -> Option<(Vec<[i32; 3]>, usize)> {
    joined(pos, &mut |p| facing_at(host, level, p))
}

/// The lowest block of the server whose block at `pos` is `block`.
fn base_of(host: &dyn ServerHost, level: LevelRef, pos: [i32; 3], block: &str) -> Option<[i32; 3]> {
    let down = match block {
        SERVER => 0,
        UPPER if level.block_property(host, pos, "part").as_deref() == Some("top") => 2,
        UPPER => 1,
        _ => return None,
    };
    let base = [pos[0], pos[1] - down, pos[2]];
    facing_at(host, level, base).map(|_| base)
}

// ---- Its power: the cells' ----

/// A rack's cell in `slot`: its stack, tier and energy.
fn cell_in(host: &dyn ServerHost, rack: BlockEntityRef, slot: usize) -> Option<(ItemStack, &'static Tier, u32)> {
    let stack = rack.item_slot(host, slot as u32).ok().flatten()?;
    let (tier, energy) = cell::rack_energy(host, &stack)?;
    Some((stack, tier, energy))
}

/// The power a server holds, the most it can, and how many cells it has.
fn totals(host: &dyn ServerHost, level: LevelRef, racks: &[[i32; 3]]) -> (u64, u64, usize) {
    let (mut have, mut max, mut n) = (0, 0, 0);
    for (i, pos) in racks.iter().enumerate() {
        let Some(rack) = host.block_entity(level, *pos) else { continue };
        for slot in 0..slots_at(i) {
            if let Some((_, tier, energy)) = cell_in(host, rack, slot) {
                have += u64::from(energy);
                max += u64::from(cell::rack_capacity(tier));
                n += 1;
            }
        }
    }
    (have, max, n)
}

/// `have` of `max` as the game's 32-bit amounts: past what they hold, both scaled down alike, so it
/// never looks full (or empty) when it isn't.
pub fn narrow(have: u64, max: u64) -> (u32, u32) {
    let top = i32::MAX as u64;
    if max <= top {
        return (have as u32, max as u32);
    }
    let mut shown = (u128::from(have) * u128::from(top) / u128::from(max)) as u64;
    if shown == 0 && have > 0 {
        shown = 1;
    }
    (shown as u32, top as u32)
}

/// The server's energy, as the game's: any side of any of its blocks.
pub struct ServerEnergy {
    level: LevelRef,
    pos: [i32; 3],
}

impl ServerEnergy {
    pub fn new(host: &dyn ServerHost, level: LevelRef, pos: [i32; 3]) -> Option<Self> {
        let block = level.block(host, pos)?.id(host);
        Some(Self { level, pos: base_of(host, level, pos, &block)? })
    }

    fn shown(&self, host: &dyn ServerHost) -> (u32, u32) {
        let Some((racks, _)) = group(host, self.level, self.pos) else { return (0, 0) };
        if mode(host, self.level, &racks) == Mode::Drives {
            return (drive_power(host, self.level, racks[0]), drive_power_cap(racks.len()));
        }
        let (have, max, _) = totals(host, self.level, &racks);
        narrow(have, max)
    }

    /// A server of drives: power piped in fills its own store, and none is taken out.
    fn drive_shift(&self, host: &mut dyn ServerHost, amount: u32, fill: bool) -> Option<u32> {
        let (racks, _) = group(&*host, self.level, self.pos)?;
        if mode(&*host, self.level, &racks) != Mode::Drives {
            return None;
        }
        if !fill {
            return Some(0);
        }
        let have = drive_power(&*host, self.level, racks[0]);
        let went = drive_power_cap(racks.len()).saturating_sub(have).min(amount);
        if went > 0 {
            set_drive_power(host, self.level, racks[0], have + went);
        }
        Some(went)
    }

    /// Moves up to `amount` into (`fill`) or out of the cells, in order.
    fn shift(&self, host: &mut dyn ServerHost, tx: &mod_api::Transaction, amount: u32, fill: bool) -> u32 {
        let Some((racks, _)) = group(host, self.level, self.pos) else { return 0 };
        let mut left = amount;
        for (i, pos) in racks.iter().enumerate() {
            if left == 0 {
                break;
            }
            let Some(rack) = host.block_entity(self.level, *pos) else { continue };
            let mut wrote = false;
            for slot in 0..slots_at(i) {
                if left == 0 {
                    break;
                }
                let Some((stack, tier, energy)) = cell_in(host, rack, slot) else { continue };
                let n = left.min(tier.rate).min(if fill { cell::rack_capacity(tier).saturating_sub(energy) } else { energy });
                if n == 0 {
                    continue;
                }
                let Some(stack) = cell::with_energy(stack, if fill { energy + n } else { energy - n }) else { continue };
                if matches!(rack.set_item_slot(host, tx, slot as u32, Some(stack)), Ok(true)) {
                    left -= n;
                    wrote = true;
                }
            }
            if wrote {
                let _ = rack.set_changed(host);
            }
        }
        amount - left
    }
}

impl mod_api::EnergyHandler for ServerEnergy {
    fn amount(&self, host: &mut dyn ServerHost) -> u32 {
        self.shown(host).0
    }
    fn capacity(&self, host: &mut dyn ServerHost) -> u32 {
        self.shown(host).1
    }
    // A drive server's store is the mod's own: a move counts at once, as the Doll Charger's does.
    fn insert(&self, host: &mut dyn ServerHost, tx: &mod_api::Transaction, amount: u32) -> u32 {
        self.drive_shift(host, amount, true).unwrap_or_else(|| self.shift(host, tx, amount, true))
    }
    fn extract(&self, host: &mut dyn ServerHost, tx: &mod_api::Transaction, amount: u32) -> u32 {
        self.drive_shift(host, amount, false).unwrap_or_else(|| self.shift(host, tx, amount, false))
    }
}

// ---- A drive server's power: a little for each drive, as Refined Storage's disk drives ----

/// What each drive takes a tick (Refined Storage's 1 FE/t a disk; the rack itself takes none).
pub const DRIVE_FE: u32 = 1;
/// What a drive server holds, for each rack joined (a Refined Storage controller's 32k).
pub const DRIVE_POWER_PER_RACK: u32 = 32_000;
/// How often the drives are paid for, in ticks.
const DRIVE_PAY_EVERY: u32 = 20;
/// Where the leftmost rack keeps the server's power.
const DRIVE_POWER: &str = "drive_power";

pub fn drive_power_cap(racks: usize) -> u32 {
    DRIVE_POWER_PER_RACK.saturating_mul(racks.max(1) as u32)
}

/// What `drives` drives take a tick.
pub fn drive_draw(drives: usize) -> u32 {
    DRIVE_FE.saturating_mul(drives as u32)
}

/// Whether `have` pays for `drives` drives' next second: until then they hand out and take nothing.
pub fn drives_powered(have: u32, drives: usize) -> bool {
    have >= drive_draw(drives).saturating_mul(DRIVE_PAY_EVERY)
}

/// The power left after paying for `drives` drives' second, or none if it does not reach.
pub fn after_paying(have: u32, drives: usize) -> Option<u32> {
    have.checked_sub(drive_draw(drives).saturating_mul(DRIVE_PAY_EVERY))
}

fn drive_power(host: &dyn ServerHost, level: LevelRef, key: [i32; 3]) -> u32 {
    let data = host.block_entity(level, key).and_then(|e| e.data(host));
    match data.as_ref().and_then(|d| d.get(&DRIVE_POWER.into())) {
        Some(Tag::Int(n)) => (*n).max(0) as u32,
        _ => 0,
    }
}

fn set_drive_power(host: &mut dyn ServerHost, level: LevelRef, key: [i32; 3], n: u32) {
    let Some(rack) = host.block_entity(level, key) else { return };
    let mut patch = Compound::new();
    patch.insert(DRIVE_POWER.into(), Tag::Int(n.min(i32::MAX as u32) as i32));
    let _ = rack.merge_data(host, patch);
}

/// One second of a drive server's drives paid for from its power, if it has enough.
fn pay_drives(host: &mut dyn ServerHost, level: LevelRef, racks: &[[i32; 3]]) {
    if mode(&*host, level, racks) != Mode::Drives {
        return;
    }
    let drives = drives_in(&*host, level, racks).len();
    let have = drive_power(&*host, level, racks[0]);
    let cap = drive_power_cap(racks.len());
    let left = after_paying(have, drives).unwrap_or(have).min(cap);
    if left != have {
        set_drive_power(host, level, racks[0], left);
    }
}

// ---- Its drives: racks of drives alone are one item store ----

/// What a server's racks hold: nothing yet, cells, drives, or both (which neither works with).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Mode {
    #[default]
    Empty,
    Cells,
    Drives,
    Mixed,
}

impl Mode {
    fn code(self) -> i32 {
        self as i32
    }
    fn of_code(n: i32) -> Self {
        match n {
            1 => Self::Cells,
            2 => Self::Drives,
            3 => Self::Mixed,
            _ => Self::Empty,
        }
    }
    /// With a stack of `item` in it too.
    pub fn with(self, item: &str) -> Self {
        let kind = if cell::tier(item).is_some() {
            Self::Cells
        } else if crate::drive::drive(item).is_some() {
            Self::Drives
        } else {
            return self;
        };
        match self {
            Self::Empty => kind,
            m if m == kind => m,
            _ => Self::Mixed,
        }
    }
}

/// What the joined `racks` hold.
fn mode(host: &dyn ServerHost, level: LevelRef, racks: &[[i32; 3]]) -> Mode {
    let mut m = Mode::Empty;
    for (i, pos) in racks.iter().enumerate() {
        let Some(rack) = host.block_entity(level, *pos) else { continue };
        for slot in 0..slots_at(i) {
            if let Ok(Some(stack)) = rack.item_slot(host, slot as u32) {
                m = m.with(&stack.item().id(host));
            }
        }
    }
    m
}

/// The drives of `racks`, in order: the rack, its slot, the stack and its drive.
fn drives_in(host: &dyn ServerHost, level: LevelRef, racks: &[[i32; 3]]) -> Vec<(BlockEntityRef, usize, ItemStack, &'static crate::drive::Drive)> {
    let mut out = Vec::new();
    for (i, pos) in racks.iter().enumerate() {
        let Some(rack) = host.block_entity(level, *pos) else { continue };
        for slot in 0..slots_at(i) {
            if let Ok(Some(stack)) = rack.item_slot(host, slot as u32)
                && let Some(d) = crate::drive::drive(&stack.item().id(host))
            {
                out.push((rack, slot, stack, d));
            }
        }
    }
    out
}

/// The items a server's drives hold, the most they can, and how many drives.
fn drive_totals(host: &dyn ServerHost, level: LevelRef, racks: &[[i32; 3]]) -> (u64, u64, usize) {
    let drives = drives_in(host, level, racks);
    let have = drives.iter().map(|(_, _, s, _)| crate::drive::total(&crate::drive::contents(host, s))).sum();
    (have, drives.iter().map(|d| d.3.items).sum(), drives.len())
}

/// The place a server is known by, whichever of its blocks is reached: its leftmost rack's lowest
/// block, so the terminal counts it once.
pub fn key_of(host: &dyn ServerHost, level: LevelRef, pos: [i32; 3], block: &str) -> Option<[i32; 3]> {
    let base = base_of(host, level, pos, block)?;
    group(host, level, base).and_then(|(racks, _)| racks.first().copied())
}

thread_local! {
    /// The last store read: its dimension, place and tick, and what it held then.
    static READ: std::cell::RefCell<Option<(String, [i32; 3], u64, std::rc::Rc<Vec<(ItemStack, u64)>>)>> = const { std::cell::RefCell::new(None) };
}

/// A server of drives alone, as the game's item store: each kind its drives hold one index, and
/// one more, empty, to put new things in.
pub struct DriveStore {
    level: LevelRef,
    base: [i32; 3],
}

impl DriveStore {
    pub fn new(host: &dyn ServerHost, level: LevelRef, pos: [i32; 3]) -> Option<Self> {
        let block = level.block(host, pos)?.id(host);
        let base = key_of(host, level, pos, &block)?;
        let (racks, _) = group(host, level, base)?;
        if mode(host, level, &racks) != Mode::Drives {
            return None;
        }
        // Without power the drives keep what they hold, but nothing reaches it.
        drives_powered(drive_power(host, level, racks[0]), drives_in(host, level, &racks).len()).then_some(Self { level, base })
    }

    fn drives(&self, host: &dyn ServerHost) -> Vec<(BlockEntityRef, usize, ItemStack, &'static crate::drive::Drive)> {
        group(host, self.level, self.base).map_or_else(Vec::new, |(racks, _)| drives_in(host, self.level, &racks))
    }

    /// Every kind held, with how many, read once a tick.
    fn entries(&self, host: &dyn ServerHost) -> std::rc::Rc<Vec<(ItemStack, u64)>> {
        let dim = self.level.dimension_id().to_owned();
        let now = crate::ticks();
        if let Some(hit) = READ.with(|r| {
            r.borrow().as_ref().filter(|(d, p, t, _)| *d == dim && *p == self.base && *t == now).map(|e| e.3.clone())
        }) {
            return hit;
        }
        let mut list: Vec<(ItemStack, u64)> = Vec::new();
        for (_, _, stack, _) in self.drives(host) {
            for (item, n) in crate::drive::contents(host, &stack) {
                match list.iter_mut().find(|e| ItemResource::of(&e.0).matches(&item)) {
                    Some(e) => e.1 += n,
                    None => list.push((item, n)),
                }
            }
        }
        let list = std::rc::Rc::new(list);
        READ.with(|r| *r.borrow_mut() = Some((dim, self.base, now, list.clone())));
        list
    }

    fn forget() {
        READ.with(|r| *r.borrow_mut() = None);
    }

    /// How much more of `resource` the drives take.
    fn room(&self, host: &dyn ServerHost, resource: &ItemResource) -> u64 {
        if !crate::drive::storable(&resource.item().id(host)) {
            return 0;
        }
        self.drives(host)
            .iter()
            .map(|(_, _, stack, d)| {
                let list = crate::drive::contents(host, stack);
                let free = d.items.saturating_sub(crate::drive::total(&list));
                if list.iter().any(|e| resource.matches(&e.0)) || list.len() < d.kinds { free } else { 0 }
            })
            .sum()
    }

    /// Puts up to `amount` of `resource` in: first in drives that hold it, then wherever there is room.
    fn put(&self, host: &mut dyn ServerHost, tx: &mod_api::Transaction, resource: &ItemResource, amount: u32) -> u32 {
        if amount == 0 || !crate::drive::storable(&resource.item().id(&*host)) {
            return 0;
        }
        let drives = self.drives(&*host);
        let mut left = u64::from(amount);
        for holding in [true, false] {
            for (rack, slot, stack, d) in &drives {
                if left == 0 {
                    break;
                }
                let mut list = crate::drive::contents(&*host, stack);
                if list.iter().any(|e| resource.matches(&e.0)) != holding {
                    continue;
                }
                let Some(one) = resource.to_stack(1) else { return 0 };
                let n = crate::drive::add(&mut list, |s| resource.matches(s), || one, left, d.items, d.kinds);
                if n == 0 {
                    continue;
                }
                let Some(next) = crate::drive::with_contents(&*host, stack.clone(), &list) else { continue };
                if matches!(rack.set_item_slot(host, tx, *slot as u32, Some(next)), Ok(true)) {
                    left -= n;
                    let _ = rack.set_changed(host);
                }
            }
            // A drive written in the first pass is read again in the second.
            if left > 0 && holding {
                return amount - left as u32 + self.put_new(host, tx, resource, left as u32);
            }
        }
        Self::forget();
        amount - left as u32
    }

    /// The second pass of [`put`](Self::put), over the drives as they are now.
    fn put_new(&self, host: &mut dyn ServerHost, tx: &mod_api::Transaction, resource: &ItemResource, amount: u32) -> u32 {
        let mut left = u64::from(amount);
        for (rack, slot, stack, d) in self.drives(&*host) {
            if left == 0 {
                break;
            }
            let mut list = crate::drive::contents(&*host, &stack);
            let Some(one) = resource.to_stack(1) else { break };
            let n = crate::drive::add(&mut list, |s| resource.matches(s), || one, left, d.items, d.kinds);
            if n == 0 {
                continue;
            }
            let Some(next) = crate::drive::with_contents(&*host, stack.clone(), &list) else { continue };
            if matches!(rack.set_item_slot(host, tx, slot as u32, Some(next)), Ok(true)) {
                left -= n;
                let _ = rack.set_changed(host);
            }
        }
        Self::forget();
        amount - left as u32
    }

    /// Takes up to `amount` of `resource` out, from whichever drives hold it.
    fn take(&self, host: &mut dyn ServerHost, tx: &mod_api::Transaction, resource: &ItemResource, amount: u32) -> u32 {
        let mut left = u64::from(amount);
        for (rack, slot, stack, _) in self.drives(&*host) {
            if left == 0 {
                break;
            }
            let mut list = crate::drive::contents(&*host, &stack);
            let n = crate::drive::remove(&mut list, |s| resource.matches(s), left);
            if n == 0 {
                continue;
            }
            let Some(next) = crate::drive::with_contents(&*host, stack.clone(), &list) else { continue };
            if matches!(rack.set_item_slot(host, tx, slot as u32, Some(next)), Ok(true)) {
                left -= n;
                let _ = rack.set_changed(host);
            }
        }
        Self::forget();
        amount - left as u32
    }
}

impl mod_api::ResourceHandler<ItemResource> for DriveStore {
    fn size(&self, host: &mut dyn ServerHost) -> usize {
        self.entries(&*host).len() + 1
    }
    fn resource(&self, host: &mut dyn ServerHost, index: usize) -> Option<ItemResource> {
        self.entries(&*host).get(index).map(|e| ItemResource::of(&e.0))
    }
    fn amount(&self, host: &mut dyn ServerHost, index: usize) -> u32 {
        self.entries(&*host).get(index).map_or(0, |e| e.1.min(u64::from(u32::MAX)) as u32)
    }
    fn capacity(&self, host: &mut dyn ServerHost, index: usize, resource: &ItemResource) -> u32 {
        let have = self.entries(&*host).get(index).filter(|e| resource.matches(&e.0)).map_or(0, |e| e.1);
        (have + self.room(&*host, resource)).min(u64::from(u32::MAX)) as u32
    }
    fn is_valid(&self, host: &mut dyn ServerHost, _: usize, resource: &ItemResource) -> bool {
        crate::drive::storable(&resource.item().id(&*host))
    }
    fn insert(&self, host: &mut dyn ServerHost, tx: &mod_api::Transaction, _: usize, resource: &ItemResource, amount: u32) -> u32 {
        self.put(host, tx, resource, amount)
    }
    fn extract(&self, host: &mut dyn ServerHost, tx: &mod_api::Transaction, _: usize, resource: &ItemResource, amount: u32) -> u32 {
        self.take(host, tx, resource, amount)
    }
    fn insert_any(&self, host: &mut dyn ServerHost, tx: &mod_api::Transaction, resource: &ItemResource, amount: u32) -> u32 {
        self.put(host, tx, resource, amount)
    }
    fn extract_any(&self, host: &mut dyn ServerHost, tx: &mod_api::Transaction, resource: &ItemResource, amount: u32) -> u32 {
        self.take(host, tx, resource, amount)
    }
}

/// Its slots: no side reaches them (hoppers and item pipes leave the cells alone).
pub fn container() -> ModContainer {
    ModContainer {
        slots: SLOTS + BONUS,
        faces: Default::default(),
        inputs: Vec::new(),
        outputs: Vec::new(),
        menu: Some(SERVER.to_owned()),
    }
}

// ---- Setting it down, joining, and taking it away ----

/// `state` (its text) with `property` set to `value`.
pub fn with_property(state: &str, property: &str, value: &str) -> Option<String> {
    let (block, props) = state.split_once('[')?;
    let mut found = false;
    let props: Vec<String> = props
        .strip_suffix(']')?
        .split(',')
        .map(|kv| match kv.split_once('=') {
            Some((k, _)) if k == property => {
                found = true;
                format!("{k}={value}")
            }
            _ => kv.to_owned(),
        })
        .collect();
    found.then(|| format!("{block}[{}]", props.join(",")))
}

/// The rack at `pos` made to show what stands beside it (its walls), and its cells past what it now
/// holds moved to free slots of its server, or dropped.
fn settle(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3]) {
    let Some((racks, index)) = group(host, level, pos) else { return };
    let quiet = BlockUpdateFlags::CLIENTS | BlockUpdateFlags::KNOWN_SHAPE;
    let side = |there: bool| if there { "true" } else { "false" };
    // A server with drives in shows red on its top.
    let red = matches!(mode(host, level, &racks), Mode::Drives | Mode::Mixed);
    for dy in 0..3 {
        let at = [pos[0], pos[1] + dy, pos[2]];
        let Some(now) = level.block_state(host, at).and_then(|s| host.block_state_string(s)) else { continue };
        if !now.starts_with(SERVER) {
            continue;
        }
        let Some(mut next) = with_property(&now, "left", side(index > 0))
            .and_then(|s| with_property(&s, "right", side(index + 1 < racks.len())))
        else {
            continue;
        };
        if let Some(lit) = with_property(&next, "drives", side(red)) {
            next = lit;
        }
        if next != now
            && let Some(state) = host.block_state_id(&next)
        {
            let _ = level.set_block(host, at, state, quiet);
        }
    }
    if slots_at(index) > SLOTS {
        return;
    }
    let Some(rack) = host.block_entity(level, pos) else { return };
    for slot in SLOTS..SLOTS + BONUS {
        let Ok(Some(stack)) = rack.item_slot(host, slot as u32) else { continue };
        let free = racks.iter().enumerate().find_map(|(i, p)| {
            let r = host.block_entity(level, *p)?;
            (0..slots_at(i)).find(|s| matches!(r.item_slot(&*host, *s as u32), Ok(None))).map(|s| (r, s))
        });
        let out = stack.clone();
        let moved = host
            .transaction(|host, tx| {
                if !rack.set_item_slot(host, tx, slot as u32, None).map_err(|_| ())? {
                    return Err(());
                }
                if let Some((to, s)) = free
                    && !to.set_item_slot(host, tx, s as u32, Some(out)).map_err(|_| ())?
                {
                    return Err(());
                }
                Ok(())
            })
            .is_ok();
        if !moved {
            continue;
        }
        let _ = rack.set_changed(host);
        match free {
            Some((to, _)) => {
                let _ = to.set_changed(host);
            }
            None => crate::drop_stack(host, level, pos, stack),
        }
    }
}

/// The blocks a click opens or works, so a server in hand is not set down on them.
fn works(host: &dyn ServerHost, level: LevelRef, pos: [i32; 3], block: &str) -> bool {
    const WORDS: [&str; 12] = [
        "door", "button", "lever", "crafting_table", "anvil", "stonecutter", "grindstone", "loom", "fence_gate", "_bed",
        "cartography", "smithing",
    ];
    host.block_entity(level, pos).is_some() || WORDS.iter().any(|w| block.contains(w))
}

/// Who has a server's screen open: the rack, its dimension, and the power it held last look.
struct Open {
    dimension: String,
    pos: [i32; 3],
    before: Option<u64>,
}

static OPEN: LazyLock<Mutex<HashMap<u128, Open>>> = LazyLock::new(Default::default);
/// The arrows pressed: who, the rack they go on from, and whether to the right.
static TURNS: LazyLock<Mutex<Vec<(u128, [i32; 3], bool)>>> = LazyLock::new(Default::default);
/// The racks whose block entity ticked lately, to look at their neighbours (no level is given there).
static LIVE: LazyLock<Mutex<HashSet<[i32; 3]>>> = LazyLock::new(Default::default);

fn open(host: &mut dyn ServerHost, player: u128, level: LevelRef, pos: [i32; 3]) {
    settle(host, level, pos);
    show(host, level, pos, None);
    let Some(entity) = host.block_entity(level, pos) else { return };
    crate::ensure_slots(host, entity, container().slots);
    let Some(p) = host.player(player) else { return };
    if !matches!(p.open_menu(host, entity), Ok(true)) {
        return;
    }
    let dimension = level.dimension_id().to_owned();
    if let Ok(mut o) = OPEN.lock() {
        o.insert(player, Open { dimension, pos, before: None });
    }
}

/// A right-click: a server opens its screen, and one in hand is set down, if there is room.
pub fn click_block(host: &mut dyn ServerHost, click: &mod_api::BlockClick<'_>) -> Option<()> {
    let player = host.player(click.player)?;
    let level = player.level(host)?;
    let here = level.block(host, click.pos)?.id(host);
    let sneaking = player.is_secondary_use_active(host) == Some(true);
    let holding = click.stack.is_some_and(|s| s.item().id(host) == SERVER);
    let on_server = here == SERVER || here == UPPER;
    if on_server && !holding && !(sneaking && click.stack.is_some()) {
        let base = base_of(host, level, click.pos, &here)?;
        if crate::fresh_click(click.player) {
            open(host, click.player, level, base);
        }
        return Some(());
    }
    if !holding || (!sneaking && !on_server && works(host, level, click.pos, &here)) {
        return None;
    }
    if !crate::fresh_click(click.player) {
        return Some(());
    }
    let free = |host: &dyn ServerHost, pos: [i32; 3]| {
        level.block_state(host, pos).is_some_and(|s| host.block_states().replaceable(s) == Some(true))
    };
    let target = if free(host, click.pos) { click.pos } else { add(click.pos, click.hit.face, 1) };
    let feet = player.entity().position(host)?;
    // In the way: a block, or the player.
    let stands = [0, 2].iter().all(|&axis| {
        feet[axis] + 0.3 > f64::from(target[axis]) && feet[axis] - 0.3 < f64::from(target[axis] + 1)
    }) && feet[1] + 1.8 > f64::from(target[1])
        && feet[1] < f64::from(target[1] + 3);
    if stands || !(0..3).all(|dy| free(host, [target[0], target[1] + dy, target[2]])) {
        crate::action_bar(host, click.player, "A Kappa Server needs a space three blocks tall");
        return Some(());
    }
    // Its front to the player.
    let facing = match crate::gadget::facing(player.entity().rotation(host)?[0]) {
        [0, _, 1] => "north",
        [0, _, -1] => "south",
        [1, _, 0] => "west",
        _ => "east",
    };
    let base = host.block_state_id(&format!("{SERVER}[facing={facing},left=false,right=false]"))?;
    let middle = host.block_state_id(&format!("{UPPER}[facing={facing},left=false,part=middle,right=false]"))?;
    let top = host.block_state_id(&format!("{UPPER}[facing={facing},left=false,part=top,right=false]"))?;
    player.place_block(host, level, target, base, false).ok()?;
    let quiet = BlockUpdateFlags::CLIENTS | BlockUpdateFlags::KNOWN_SHAPE;
    for (dy, state) in [(1, middle), (2, top)] {
        let _ = level.set_block(host, add(target, [0, 1, 0], dy), state, quiet);
    }
    (0..3).for_each(|dy| crate::pipes::look_beside(add(target, [0, 1, 0], dy)));
    if let Some((racks, _)) = group(host, level, target) {
        for rack in racks {
            settle(host, level, rack);
        }
    }
    if player.has_infinite_materials(host) != Some(true) {
        let slot = if click.hand == Hand::Off { 40 } else { player.selected_slot(host)? as u32 };
        let _ = player.set_inventory_slot(host, slot, click.stack?.clone().shrink(1));
    }
    level.play_sound(host, "minecraft:block.metal.place", target.map(|v| f64::from(v) + 0.5), SoundSource::Blocks, 1.0, 1.0);
    Some(())
}

/// One of a server's upper blocks broken: its lowest goes too, which drops its cells, and the server
/// itself but for a creative player.
pub fn broken(host: &mut dyn ServerHost, pos: [i32; 3], block: &str) {
    if block != UPPER {
        return;
    }
    let Some(player) = host.players().acting_player() else { return };
    let Some(level) = player.level(host) else { return };
    let (Some(base), Some(air)) = (base_of(host, level, pos, block), host.block_state_id("minecraft:air")) else { return };
    if player.has_infinite_materials(host) != Some(true) {
        return;
    }
    let flags = BlockUpdateFlags::CLIENTS | BlockUpdateFlags::KNOWN_SHAPE | BlockUpdateFlags::SUPPRESS_DROPS;
    let _ = level.set_block(host, base, air, flags);
}

// ---- Its screen ----

/// What a rack's screen shows.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Shown {
    pub stored: u64,
    pub capacity: u64,
    pub racks: usize,
    pub index: usize,
    pub cells: usize,
    /// The change a tick.
    pub net: i32,
    /// Cells, drives, or both.
    pub mode: Mode,
    /// A drive server's own power, the most it holds, and what its drives take a tick.
    pub power: u32,
    pub power_cap: u32,
    pub draw: u32,
}

impl Shown {
    /// In 16-bit halves, as menu data goes.
    pub fn encode(&self) -> Vec<i32> {
        let mut out = Vec::with_capacity(SHOWN_LEN);
        for v in [self.stored, self.capacity] {
            out.extend((0..4).map(|i| ((v >> (16 * i)) & 0xFFFF) as i32));
        }
        out.extend([self.racks as i32, self.index as i32, self.cells as i32]);
        let net = self.net as u32;
        out.extend([(net & 0xFFFF) as i32, (net >> 16) as i32]);
        out.push(self.mode.code());
        out.resize(14, 0);
        for v in [self.power, self.power_cap] {
            out.extend([(v & 0xFFFF) as i32, (v >> 16) as i32]);
        }
        out.push(self.draw.min(0xFFFF) as i32);
        out.resize(SHOWN_LEN, 0);
        out
    }

    pub fn decode(data: &[i32]) -> Option<Self> {
        if data.len() < 13 {
            return None;
        }
        let half = |i: usize| u64::from(data[i] as u32 & 0xFFFF);
        let long = |i: usize| (0..4).map(|k| half(i + k) << (16 * k)).sum::<u64>();
        let at = |i: usize| data.get(i).map_or(0, |d| *d as u32 & 0xFFFF);
        let word = |i: usize| at(i) | (at(i + 1) << 16);
        Some(Self {
            stored: long(0),
            capacity: long(4),
            racks: half(8) as usize,
            index: half(9) as usize,
            cells: half(10) as usize,
            net: (half(11) | (half(12) << 16)) as u32 as i32,
            mode: Mode::of_code(data.get(13).copied().unwrap_or(0)),
            power: word(14),
            power_cap: word(16),
            draw: data.get(18).map_or(0, |d| *d as u32 & 0xFFFF),
        })
    }
}

/// How many numbers a rack's screen is sent.
pub const SHOWN_LEN: usize = 19;

/// How often an open screen's numbers are looked at again, in ticks.
const EVERY: u64 = 4;

/// The rack's numbers put in its menu: the server's power now.
fn show(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], before: Option<u64>) -> Option<u64> {
    let (racks, index) = group(host, level, pos)?;
    let mode = mode(host, level, &racks);
    let (stored, capacity, cells) =
        if mode == Mode::Drives { drive_totals(host, level, &racks) } else { totals(host, level, &racks) };
    let net = before.map_or(0, |b| (stored as i64 - b as i64) / EVERY as i64);
    let net = net.clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32;
    let (power, power_cap, draw) = if mode == Mode::Drives {
        (drive_power(host, level, racks[0]), drive_power_cap(racks.len()), drive_draw(cells))
    } else {
        (0, 0, 0)
    };
    let data = Shown { stored, capacity, racks: racks.len(), index, cells, net, mode, power, power_cap, draw }.encode();
    let entity = host.block_entity(level, pos)?;
    if entity.data_slots(host).as_ref() != Some(&data) {
        let _ = entity.set_data_slots(host, data);
    }
    Some(stored)
}

/// Each tick: the arrows pressed, the open screens' numbers, and (each second) the racks' neighbours.
pub fn tick(host: &mut dyn ServerHost, tick: u64) {
    let turns = TURNS.lock().map(|mut t| std::mem::take(&mut *t)).unwrap_or_default();
    for (player, pos, right) in turns {
        let Some(level) = host.player(player).and_then(|p| p.level(host)) else { continue };
        let Some((racks, index)) = group(host, level, pos) else { continue };
        let to = if right { index + 1 } else { index.wrapping_sub(1) };
        if let Some(to) = racks.get(to).copied() {
            open(host, player, level, to);
        }
    }
    if tick % EVERY == 0 {
        let open: Vec<(u128, String, [i32; 3], Option<u64>)> = OPEN
            .lock()
            .map(|o| o.iter().map(|(p, o)| (*p, o.dimension.clone(), o.pos, o.before)).collect())
            .unwrap_or_default();
        for (player, dimension, pos, before) in open {
            let now = host.level(&dimension).and_then(|level| show(host, level, pos, before));
            if let Ok(mut o) = OPEN.lock() {
                match (now, o.get_mut(&player)) {
                    (Some(now), Some(o)) if o.pos == pos => o.before = Some(now),
                    (None, Some(_)) => {
                        o.remove(&player);
                    }
                    _ => {}
                }
            }
        }
    }
    if tick % 20 == 0 {
        let live = LIVE.lock().map(|mut l| std::mem::take(&mut *l)).unwrap_or_default();
        if live.is_empty() {
            return;
        }
        let levels = crate::levels_played(host);
        let mut paid: HashSet<(String, [i32; 3])> = HashSet::new();
        for pos in live {
            for level in &levels {
                if crate::is_loaded_at(host, *level, pos) && facing_at(host, *level, pos).is_some() {
                    settle(host, *level, pos);
                    if let Some((racks, _)) = group(host, *level, pos)
                        && paid.insert((level.dimension_id().to_owned(), racks[0]))
                    {
                        pay_drives(host, *level, &racks);
                    }
                }
            }
        }
    }
}

pub fn menu_closed(event: &mod_api::MenuClosedEvent) {
    if let Ok(mut o) = OPEN.lock() {
        o.remove(&event.uuid);
    }
}

pub struct SlotRules;

impl mod_api::MenuPart for SlotRules {
    fn menu_subscribed(&self) -> &'static [Option<mod_api::HookId>] {
        &[mod_api::hook_ids::menu_slot_rules]
    }

    fn menu_slot_rules(&self, host: &dyn Host, event: &mut mod_api::MenuSlotRulesEvent<'_>) {
        slot_rules(host, event);
    }
}

/// Which slots take a stack: Kappa Cells, one each, and the last ten only on every fifth rack.
pub fn slot_rules(host: &dyn Host, event: &mut mod_api::MenuSlotRulesEvent<'_>) {
    if event.menu != SERVER || event.container != mod_api::MenuContainer::Main {
        return;
    }
    event.max_stack = 1;
    let id = event.stack.item().id(host);
    // Not the creative cells: a rack's power is the sum of its cells'.
    let is_cell = cell::tier(&id).is_some_and(|t| !t.full);
    let is_drive = crate::drive::drive(&id).is_some();
    if !is_cell && !is_drive {
        event.may_place = false;
    }
    let shown = event.context.player.zip(event.context.pos).and_then(|(player, pos)| {
        let level = host.player(player)?.level(host)?;
        Shown::decode(&host.block_entity(level, pos)?.data_slots(host)?)
    });
    // Drives and cells never share a server: joined racks are all of one or of the other.
    match shown.map(|s| s.mode) {
        Some(Mode::Cells) if is_drive => event.may_place = false,
        Some(Mode::Drives) if is_cell => event.may_place = false,
        Some(Mode::Mixed) => event.may_place = false,
        _ => {}
    }
    if event.slot >= SLOTS && shown.is_some_and(|s| slots_at(s.index) == SLOTS) {
        event.may_place = false;
    }
}

const WIDTH: f32 = 194.0;
const HEIGHT: f32 = 214.0;
const NUMBERS: [f32; 4] = [8.0, 18.0, 166.0, 38.0];
const BAR: [f32; 4] = [180.0, 18.0, 6.0, 38.0];
const PREV: [f32; 4] = [8.0, 4.0, 12.0, 12.0];
const NEXT: [f32; 4] = [174.0, 4.0, 12.0, 12.0];
const ROWS: [f32; 3] = [61.0, 79.0, 101.0];
const INVENTORY: [f32; 2] = [17.0, 132.0];

fn slot_at(i: usize) -> [f32; 2] {
    [8.0 + 18.0 * (i % 10) as f32, ROWS[i / 10]]
}

/// Whether the server's block `me` still has the piece it needs in `direction`, where `there` is.
pub fn whole(me: &str, direction: Direction, there: &str) -> bool {
    let part = |s: &str| {
        if s.starts_with(UPPER) {
            if s.contains("part=top") { 2 } else { 1 }
        } else if s.starts_with(SERVER) {
            0
        } else {
            9
        }
    };
    match (part(me), direction) {
        (0, Direction::Up) => part(there) == 1,
        (1, Direction::Up) => part(there) == 2,
        (1, Direction::Down) => part(there) == 0,
        (2, Direction::Down) => part(there) == 1,
        _ => true,
    }
}

/// The cells a rack shows, a letter a slot: `k`, `u`, `g`, a drive's own letter, or `.` for none.
fn look(host: &dyn Host, items: &[Option<ItemStack>]) -> String {
    (0..SLOTS + BONUS)
        .map(|i| {
            let id = items.get(i).and_then(|s| s.as_ref()).map(|s| s.item().id(host));
            if let Some(d) = id.as_deref().and_then(crate::drive::drive) {
                return d.letter;
            }
            match id.and_then(|id| cell::TIERS.iter().position(|t| t.block == id)) {
                Some(0) => 'k',
                Some(1) => 'u',
                Some(_) => 'g',
                None => '.',
            }
        })
        .collect()
}

fn look_in(nbt: &Compound) -> Option<String> {
    crate::cell::text_in(nbt, LOOK)
}

/// How wide a cell on the shelves is, and the shelves' tops (`SHELVES` in art/server.py), in pixels.
const CELL: f32 = 3.6;
pub const SHELVES: [f32; 4] = [3.0, 14.0, 25.0, 36.0];

/// Where the cell in `slot` stands, facing north: its west, bottom and north corner, in pixels.
/// Five to a shelf, from the viewer's left along the top shelf down: three in front and two behind,
/// the fifth rack's ten more on top of them.
pub fn stand(slot: usize) -> [f32; 3] {
    const SPOTS: [[f32; 2]; 5] = [[12.0, 4.0], [8.0, 4.0], [4.0, 4.0], [10.0, 9.0], [6.0, 9.0]];
    let (shelf, spot, up) = if slot < SLOTS {
        (slot / 5, slot % 5, 0.0)
    } else {
        let n = slot - SLOTS;
        (n % 4, n / 4, CELL)
    };
    let [x, z] = SPOTS[spot];
    [x - CELL / 2.0, SHELVES[3 - shelf] + up, z]
}

pub struct ServerPart;

#[mod_api::horizon_part]
impl BlockPart for ServerPart {
    /// Any of its three blocks gone takes the rest: the lowest drops it, and its cells.
    fn update_shape(&self, level: &mut dyn LevelTicksHost, event: &mut UpdateShapeEvent) -> Option<BlockState> {
        let level: &dyn LevelHost = &*level;
        let me = level.state_string(event.state)?;
        let there = level.state_string(event.neighbour).unwrap_or_default();
        if whole(&me, event.direction, &there) { Some(event.state) } else { level.block_state_id("minecraft:air") }
    }

    /// Only set down whole, by [`click_block`].
    fn state_for_placement(&self, _: &dyn LevelHost, _: &mut StateForPlacementEvent<'_>) -> Option<Option<BlockState>> {
        Some(None)
    }
}

#[mod_api::horizon_part]
impl BlockEntityPart for ServerPart {
    fn block_entity_ticks(&self, _: &dyn Host, event: &mut BlockEntityTicksEvent<'_>) {
        if event.block == SERVER {
            event.ticks = true;
        }
    }

    /// Clients told which cells stand on the shelves, when that changes (a cell's power doesn't show).
    fn block_entity_tick(&self, host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent<'_>) {
        *event.reply = mod_api::BlockEntityTickReply::Unchanged;
        if crate::ticks() % 5 != 0 {
            return;
        }
        if let Ok(mut l) = LIVE.lock() {
            l.insert(event.pos);
        }
        let now = look(&*host, &event.entity.items);
        if look_in(&event.entity.nbt).as_deref() != Some(now.as_str()) {
            event.entity.nbt.insert(LOOK.into(), Tag::String(now.as_str().into()));
            *event.reply = mod_api::BlockEntityTickReply::Changed;
            host.block_entity_sync(event.pos);
        }
    }

    fn block_entity_update_tag(&self, event: &mut BlockEntityUpdateTagEvent<'_>) -> Option<Compound> {
        let mut tag = Compound::new();
        tag.insert(LOOK.into(), Tag::String(look_in(&event.entity.nbt).unwrap_or_default().as_str().into()));
        Some(tag)
    }

    fn block_entity_submit(&self, host: &dyn ClientHost, event: &mut BlockEntitySubmitEvent<'_>) {
        let Some(cells) = look_in(&event.entity.nbt) else { return };
        let facing = host
            .block_state_string(event.state)
            .and_then(|s| s.split("facing=").nth(1).map(|f| f.split([',', ']']).next().unwrap_or_default().to_owned()))
            .unwrap_or_default();
        let draw = &mut *event.draw;
        draw.push();
        draw.rotate_about([0.0, 1.0, 0.0], crate::wind::facing_degrees(&facing), [0.5, 0.5, 0.5]);
        // Inside a solid block the light is nil: the drives and cells glow as block light 15.
        let lit = (draw.light() & 0xFF) | (15 * 16) << 8;
        draw.set_light(lit);
        for (slot, c) in cells.chars().enumerate().take(SLOTS + BONUS) {
            if let Some(d) = crate::drive::of_letter(c) {
                // Its face out, the user's side texture all round.
                use crate::drive::{DEEP, HIGH, WIDE};
                let from = crate::drive::lie(slot);
                let to = [from[0] + WIDE, from[1] + HIGH, from[2] + DEEP];
                let strip = [0.0, 6.0, 16.0, 15.0];
                let face = Some(CubeFace::new(d.face).with_uv(strip));
                let side = || Some(CubeFace::new(d.side).with_uv(strip));
                draw.cube(from, to, [side(), side(), face, side(), side(), side()], 0xFF_FFFF);
                continue;
            }
            let sprite = match c {
                'k' => "kappa_tech:block/kappa_cell",
                'u' => "kappa_tech:block/upgraded_kappa_cell",
                'g' => "kappa_tech:block/giga_kappa_cell",
                _ => continue,
            };
            let from = stand(slot);
            let face = || Some(CubeFace::new(sprite).with_uv([0.0, 0.0, 16.0, 16.0]));
            draw.cube(from, from.map(|v| v + CELL), [None, face(), face(), face(), face(), face()], 0xFF_FFFF);
        }
        draw.pop();
        draw.keep();
    }

    fn block_entity_render_bounding_box(&self, _: &dyn ClientHost, event: &mut BlockEntityRenderBoundingBoxEvent<'_>) {
        *event.bounds = [0.0, 0.0, 0.0, 1.0, 3.0, 1.0];
    }

    fn menu_button(&self, _: &mut dyn ServerHost, event: &mut mod_api::MenuButtonEvent<'_>) {
        if let Ok(mut t) = TURNS.lock()
            && t.len() < 64
        {
            t.push((event.context.player, event.context.pos, event.context.id == 1));
        }
    }

    fn screen_click(&self, _: &dyn ClientHost, event: &mut mod_api::ScreenClickEvent<'_>) -> Option<i32> {
        let s = Shown::decode(event.data)?;
        if event.right {
            None
        } else if s.index > 0 && gui_kit::over(event.at, PREV) {
            Some(0)
        } else if s.index + 1 < s.racks && gui_kit::over(event.at, NEXT) {
            Some(1)
        } else {
            None
        }
    }

    fn screen(&self, _: &dyn Host, event: &mut ScreenEvent<'_>) -> Option<Screen> {
        (event.block == SERVER).then(|| Screen {
            width: WIDTH,
            height: HEIGHT,
            slots: (0..SLOTS + BONUS).map(|i| Some(slot_at(i))).collect(),
            inventory_y: INVENTORY[1],
            inventory_x: INVENTORY[0],
            own_labels: true,
            own_background: true,
            recipe_book: None,
            recipe_book_toggle: None,
        })
    }

    fn screen_draw(&self, _: &dyn ClientHost, event: &mut ScreenDrawEvent<'_>) {
        let s = Shown::decode(event.data).unwrap_or_default();
        let mut gui = Gui::new(&mut *event.draw, event.origin);
        gui.panel(WIDTH, HEIGHT);
        let racks = s.racks.max(1);
        if racks > 1 {
            gui.title(&format!("Kappa Server: rack {} of {racks}", s.index + 1), WIDTH);
        } else {
            gui.title("Kappa Server", WIDTH);
        }
        for (rect, arrow, on) in [(PREV, "<", s.index > 0), (NEXT, ">", s.index + 1 < racks)] {
            if on {
                gui.panel_at(rect[0], rect[1], rect[2], rect[3]);
                gui.label(arrow, rect[0] + 4.0, rect[1] + 2.0);
            }
        }
        gui.inner_screen(NUMBERS[0], NUMBERS[1], NUMBERS[2], NUMBERS[3]);
        for (i, line) in lines(&s).iter().enumerate() {
            gui.screen_text(line, NUMBERS[0] + 4.0, NUMBERS[1] + 4.0 + 11.0 * i as f32);
        }
        let (have, max) = if s.mode == Mode::Drives { (u64::from(s.power), u64::from(s.power_cap)) } else { (s.stored, s.capacity) };
        let fill = if max == 0 { 0.0 } else { (have as f64 / max as f64) as f32 };
        gui.power_bar(BAR[0], BAR[1], BAR[3] - 2.0, fill);
        let here = slots_at(s.index);
        for i in 0..SLOTS + BONUS {
            let [x, y] = slot_at(i);
            gui.slot(if i < SLOTS { Slot::Power } else { Slot::Extra }, x, y);
            if i >= here {
                let (gx, gy) = (gui.x, gui.y);
                gui.draw.fill([gx + x, gy + y, 16.0, 16.0], 0xA020_2020);
            }
        }
        gui.label("Inventory", INVENTORY[0], INVENTORY[1] - 11.0);
        gui.inventory_slots(INVENTORY[0], INVENTORY[1]);
    }

    fn screen_tooltip(&self, _: &dyn ClientHost, event: &mut mod_api::ScreenTooltipEvent<'_>) {
        let s = Shown::decode(event.data).unwrap_or_default();
        if gui_kit::over(event.at, BAR) && s.mode == Mode::Drives {
            event.lines.extend(gui_kit::power_lines(u64::from(s.power), u64::from(s.power_cap)));
            event.lines.push(format!("§7Drives use {}/t ({} FE/t each)", gui_kit::fe(u64::from(s.draw)), DRIVE_FE));
            if !drives_powered(s.power, s.cells) {
                event.lines.push("§cNo power: the drives' items can't be reached".to_owned());
            }
        } else if gui_kit::over(event.at, BAR) {
            event.lines.extend(gui_kit::power_lines(s.stored, s.capacity));
        } else if s.index > 0 && gui_kit::over(event.at, PREV) {
            event.lines.push("The rack to the left".to_owned());
        } else if s.index + 1 < s.racks && gui_kit::over(event.at, NEXT) {
            event.lines.push("The rack to the right".to_owned());
        } else if slots_at(s.index) == SLOTS && gui_kit::over(event.at, [8.0, ROWS[2], 180.0, 18.0]) {
            event.lines.push("§7Every fifth rack joined holds 10 more cells".to_owned());
        }
    }
}

/// The screen's lines.
pub fn lines(s: &Shown) -> [String; 3] {
    let fe = gui_kit::fe;
    let n = crate::drive::grouped;
    match s.mode {
        Mode::Mixed => {
            return [
                "Drives and cells mixed:".to_owned(),
                "neither works. Give drives".to_owned(),
                "racks of their own".to_owned(),
            ];
        }
        Mode::Drives => {
            let moved = u64::from(s.net.unsigned_abs());
            return [
                format!("{} / {} items", n(s.stored), n(s.capacity)),
                format!("Drives: {} / {}, {}/t", s.cells, slots_of(s.racks.max(1)), fe(u64::from(s.draw))),
                match s.net {
                    _ if !drives_powered(s.power, s.cells) => "No power: pipe FE in".to_owned(),
                    0 => "Idle".to_owned(),
                    m if m > 0 => format!("Storing: +{}/t", n(moved)),
                    _ => format!("Giving out: -{}/t", n(moved)),
                },
            ];
        }
        _ => {}
    }
    let net = u64::from(s.net.unsigned_abs());
    [
        format!("{} / {}", fe(s.stored), fe(s.capacity)),
        format!("Cells: {} / {}", s.cells, slots_of(s.racks.max(1))),
        match s.net {
            0 => "Idle".to_owned(),
            n if n > 0 => format!("Filling: +{}/t", fe(net)),
            _ => format!("Emptying: -{}/t", fe(net)),
        },
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(facing: &'static str, at: &'static [i32]) -> impl FnMut([i32; 3]) -> Option<String> {
        let d = left_of(facing);
        move |p| at.iter().any(|n| add([5, 64, 5], d, *n) == p).then(|| facing.to_owned())
    }

    #[test]
    fn racks_side_by_side_join_left_to_right() {
        for facing in ["north", "east", "south", "west"] {
            let d = left_of(facing);
            let (racks, index) = joined([5, 64, 5], &mut row(facing, &[2, 1, 0, -1, -3])).unwrap();
            assert_eq!(racks, [2, 1, 0, -1].map(|n| add([5, 64, 5], d, n)));
            assert_eq!(index, 2);
        }
        assert!(joined([0, 0, 0], &mut row("north", &[0])).is_none());
    }

    #[test]
    fn racks_facing_another_way_do_not_join() {
        let mut at = |p: [i32; 3]| match p {
            [0, 0, 0] => Some("north".to_owned()),
            [1, 0, 0] | [-1, 0, 0] => Some("south".to_owned()),
            _ => None,
        };
        assert_eq!(joined([0, 0, 0], &mut at), Some((vec![[0, 0, 0]], 0)));
    }

    #[test]
    fn a_long_row_joins_no_more_than_the_most() {
        let (racks, _) = joined([0, 0, 0], &mut |_| Some("north".to_owned())).unwrap();
        assert_eq!(racks.len(), MAX_RACKS);
    }

    #[test]
    fn every_fifth_rack_holds_ten_more() {
        assert_eq!([1, 4, 5, 9, 10].map(slots_of), [20, 80, 110, 190, 220]);
        for racks in 1..=MAX_RACKS {
            assert_eq!((0..racks).map(slots_at).sum::<usize>(), slots_of(racks));
        }
    }

    #[test]
    fn the_screen_numbers_cross_in_16_bits() {
        for (net, mode) in [(0, Mode::Empty), (5, Mode::Cells), (-70_000, Mode::Drives), (i32::MIN, Mode::Mixed), (i32::MAX, Mode::Cells)] {
            let s = Shown {
                stored: 225_280_000_123,
                capacity: 225_280_000_999,
                racks: 100,
                index: 99,
                cells: 2200,
                net,
                mode,
                power: 3_199_999,
                power_cap: 3_200_000,
                draw: 2200,
            };
            let mut data = s.encode();
            assert_eq!(data.len(), SHOWN_LEN);
            assert!(data.iter().all(|d| (0..=0xFFFF).contains(d)));
            assert_eq!(Shown::decode(&data), Some(s));
            data.iter_mut().for_each(|d| *d = i32::from(*d as u16 as i16));
            assert_eq!(Shown::decode(&data), Some(s));
        }
        assert_eq!(Shown::decode(&[]), None);
    }

    #[test]
    fn drives_take_a_little_power_each() {
        assert_eq!(drive_draw(0), 0);
        assert_eq!(drive_draw(30), 30);
        assert_eq!(drive_power_cap(1), 32_000);
        assert_eq!(drive_power_cap(5), 160_000);
        // A second of 30 drives is 600 FE.
        assert!(drives_powered(600, 30));
        assert!(!drives_powered(599, 30));
        assert!(drives_powered(0, 0));
        assert_eq!(after_paying(1000, 30), Some(400));
        assert_eq!(after_paying(599, 30), None);
        // A full rack of drives runs on one rack's store for most of a minute with nothing piped in.
        assert!(drive_power_cap(1) / (drive_draw(30) * 20) >= 50);
    }

    #[test]
    fn drives_and_cells_never_share() {
        let m = Mode::Empty.with("kappa_tech:kappa_drive");
        assert_eq!(m, Mode::Drives);
        assert_eq!(m.with("kappa_tech:giga_kappa_drive"), Mode::Drives);
        assert_eq!(m.with("kappa_tech:kappa_cell"), Mode::Mixed);
        assert_eq!(Mode::Empty.with("kappa_tech:upgraded_kappa_cell").with("minecraft:dirt"), Mode::Cells);
        assert_eq!(Mode::Cells.with("kappa_tech:upgraded_kappa_drive"), Mode::Mixed);
        let s = Shown {
            stored: 1_250,
            capacity: 2_500,
            racks: 1,
            index: 0,
            cells: 1,
            net: 0,
            mode: Mode::Drives,
            power: 20,
            power_cap: 32_000,
            draw: 1,
        };
        assert_eq!(lines(&s)[0], "1,250 / 2,500 items");
        assert_eq!(lines(&s)[1], "Drives: 1 / 20, 1 FE/t");
        assert_eq!(lines(&s)[2], "Idle");
        assert_eq!(lines(&Shown { power: 19, ..s })[2], "No power: pipe FE in");
        assert!(lines(&Shown { mode: Mode::Mixed, ..s })[0].contains("mixed"));
    }

    #[test]
    fn big_servers_fit_the_games_numbers() {
        assert_eq!(narrow(5, 10), (5, 10));
        let max = 225_280_000_000;
        assert_eq!(narrow(max, max), (i32::MAX as u32, i32::MAX as u32));
        assert!(narrow(max - 1_000_000, max).0 < i32::MAX as u32);
        assert_eq!(narrow(1, max).0, 1);
        assert_eq!(narrow(0, max).0, 0);
    }

    #[test]
    fn a_property_is_set_and_the_rest_kept() {
        let s = format!("{UPPER}[facing=east,left=false,part=top,right=false]");
        assert_eq!(with_property(&s, "left", "true"), Some(format!("{UPPER}[facing=east,left=true,part=top,right=false]")));
        assert_eq!(with_property(&s, "half", "true"), None);
        assert_eq!(with_property("minecraft:air", "left", "true"), None);
    }

    #[test]
    fn a_piece_missing_takes_the_rest() {
        let (a, b, c) = (format!("{SERVER}[facing=north]"), format!("{UPPER}[part=middle]"), format!("{UPPER}[part=top]"));
        assert!(whole(&a, Direction::Up, &b) && whole(&b, Direction::Up, &c));
        assert!(whole(&b, Direction::Down, &a) && whole(&c, Direction::Down, &b));
        for (me, way) in [(&a, Direction::Up), (&b, Direction::Up), (&b, Direction::Down), (&c, Direction::Down)] {
            assert!(!whole(me, way, "minecraft:air"));
        }
        assert!(whole(&a, Direction::Down, "minecraft:air") && whole(&c, Direction::Up, "minecraft:air"));
        assert!(whole(&b, Direction::East, "minecraft:air"));
    }

    #[test]
    fn the_cells_stand_inside_and_apart() {
        let spots: Vec<[f32; 3]> = (0..SLOTS + BONUS).map(stand).collect();
        for (i, a) in spots.iter().enumerate() {
            assert!(a[0] >= 2.0 && a[0] + CELL <= 14.0 && a[2] >= 3.0 && a[2] + CELL <= 14.0, "{i} {a:?}");
            // Under the next shelf's board, or the roof.
            let top = SHELVES.iter().map(|s| s - 1.0).chain([46.0]).find(|t| *t > a[1]).unwrap();
            assert!(a[1] + CELL <= top, "{i}");
            for b in &spots[i + 1..] {
                assert!((0..3).any(|k| (a[k] - b[k]).abs() >= CELL - 0.01), "{a:?} {b:?}");
            }
        }
    }
}
