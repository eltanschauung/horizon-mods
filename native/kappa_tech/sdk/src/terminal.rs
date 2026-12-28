//! The Kappa Terminal and its network cables, after Refined Storage's grid: every container the
//! terminal's cables reach (and those right beside it) shown as one store of items, searched,
//! sorted and scrolled, with a crafting grid under it.
//!
//! - Click an item to take a stack of it onto the cursor (right-click: half a stack); shift-click
//!   it into your inventory. Click the item view with something on the cursor to put it away
//!   (right-click: one), and shift-click your inventory's items to put them away.
//! - The crafting grid is the game's own crafting table grid. The recipe book and JEI's "+" fill
//!   it from your inventory and then from the network's containers (the `recipe_sources` hook).
//! - The search box takes a name, or `@mod` for a mod's items. The button beside it sorts by
//!   count, by name or by mod.
//!
//! - It runs on power (`terminal_tools`): energy pipes fill it. Without power it neither hands
//!   out items nor crafts. Its second page has a charge slot, an energy furnace and an anvil that
//!   spend its power.
//! - Tabs down its left side: the store, the tools, and each machine with a screen on the same
//!   Universal Controller ([`MACHINES`]), whose own screen the tab opens.
//!
//! The server keeps each open terminal's item list and sends it when it changes; the client draws
//! it over the terminal's screen and sends back what was clicked by its place in that list.

use std::collections::{HashMap, HashSet};
use std::hash::{Hash, Hasher};
use std::sync::{LazyLock, Mutex};

use mod_api::{
    BlockEntityPart, BlockPart, ClientHost, Direction, Flow, HostTransaction, ITEMS, ItemPlace, ItemResource, ItemStack,
    LevelRef, MenuQuickMoveEvent, ModContainer, Screen, ScreenEvent, ServerHost, Text, Transaction,
};

use crate::pipes::{self, Pipe, SIDES};

pub const TERMINAL: &str = "kappa_tech:kappa_terminal";
pub const CABLE: &str = "kappa_tech:kappa_network_cable";
pub const MENU: &str = "kappa_tech:kappa_terminal";
/// Server to client: an open terminal's items.
pub const ITEMS_PAYLOAD: &str = "kappa_tech:terminal_items";
/// Client to server: a click on the item view.
pub const ACT_PAYLOAD: &str = "kappa_tech:terminal_act";
/// Server to client: an open terminal's power.
pub const ENERGY_PAYLOAD: &str = "kappa_tech:terminal_energy";
/// Server to client, before each of its screens opens: the page and the tabs.
pub const TABS_PAYLOAD: &str = "kappa_tech:terminal_tabs";

/// The machines a terminal has tabs for: the block, its menu and its slots.
pub const MACHINES: [(&str, &str, fn() -> ModContainer); 2] = [
    (crate::infuser::INFUSER, crate::infuser::MENU, crate::infuser::container),
    (crate::converter::CONVERTER, crate::converter::MENU, crate::converter::container),
];
/// The most machine tabs.
const MAX_MACHINES: usize = 7;
/// An act of this index or more is a press on a tab: the store, the tools, then the machines.
const TAB_ACT: u32 = 0xFFFF_FF00;
const STORE: u8 = 0;
const TOOLS: u8 = 1;

/// The most containers one terminal reaches (the engine lends at most 64 to a recipe).
pub const MAX_STORAGES: usize = 64;
/// The most kinds of item a terminal lists.
const MAX_ENTRIES: usize = 4096;
/// How often open terminals look again, in ticks.
const REFRESH_EVERY: u64 = 10;

// ---- Layout, relative to the screen's corner ----
const GRID: [f32; 2] = [8.0, 18.0];
const COLS: usize = 9;
const ROWS: usize = 5;
const SEARCH: [f32; 4] = [86.0, 4.0, 84.0, 11.0];
const SORT: [f32; 4] = [174.0, 4.0, 12.0, 11.0];
const BAR: [f32; 4] = [174.0, 18.0, 12.0, 90.0];
const CRAFT: [f32; 2] = [26.0, 116.0];
const RESULT: [f32; 2] = [120.0, 134.0];
const INVENTORY_Y: f32 = 182.0;
/// The power bar, on both pages.
const POWER: [f32; 4] = [8.0, 117.0, 12.0, 52.0];
/// The tools' page, where the crafting grid is on the first: the charge slot, the furnace (in, out)
/// over the anvil (left, right, result).
const CHARGE_AT: [f32; 2] = [32.0, 134.0];
const SMELT_IN_AT: [f32; 2] = [78.0, 120.0];
const SMELT_OUT_AT: [f32; 2] = [140.0, 120.0];
const ANVIL_LEFT_AT: [f32; 2] = [78.0, 148.0];
const ANVIL_RIGHT_AT: [f32; 2] = [106.0, 148.0];
const ANVIL_OUT_AT: [f32; 2] = [140.0, 148.0];
/// The tabs: the first one's place, and how far apart they are.
const TAB: [f32; 4] = [-22.0, 6.0, 22.0, 20.0];
const TAB_STEP: f32 = 22.0;

/// The terminal's own slots: the crafting grid (0 to 8), its result (9), then the charge slot,
/// the furnace's two and the anvil's three (`terminal_tools`). Nothing reaches them from outside.
pub fn container() -> ModContainer {
    ModContainer { slots: crate::terminal_tools::SLOTS, faces: Default::default(), inputs: vec![], outputs: vec![], menu: Some(MENU.to_owned()) }
}

pub fn screen(page: u8) -> Screen {
    let tools = page == TOOLS;
    let mut slots: Vec<Option<[f32; 2]>> = (0..9)
        .map(|i| (!tools).then_some([CRAFT[0] + 18.0 * (i % 3) as f32, CRAFT[1] + 18.0 * (i / 3) as f32]))
        .collect();
    slots.push((!tools).then_some(RESULT));
    slots.extend([CHARGE_AT, SMELT_IN_AT, SMELT_OUT_AT, ANVIL_LEFT_AT, ANVIL_RIGHT_AT, ANVIL_OUT_AT].map(|s| tools.then_some(s)));
    Screen {
        width: 194.0,
        height: INVENTORY_Y + 82.0,
        slots,
        inventory_y: INVENTORY_Y,
        inventory_x: 8.0,
        own_labels: false,
        own_background: false,
        recipe_book: None,
        recipe_book_toggle: None,
    }
}

// ================================ Server ================================

struct Session {
    dimension: String,
    pos: [i32; 3],
    /// Which list the client has: a click names an entry of it.
    generation: u32,
    list: Vec<ItemResource>,
    sent: Option<u64>,
    /// The power last sent.
    energy: Option<u32>,
}

static SESSIONS: LazyLock<Mutex<HashMap<u128, Session>>> = LazyLock::new(Default::default);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Act {
    pub generation: u32,
    /// The entry clicked, or `u32::MAX` for the view's empty part.
    pub index: u32,
    pub button: u8,
    pub shift: bool,
}

static ACTS: LazyLock<Mutex<Vec<(u128, Act)>>> = LazyLock::new(Default::default);

/// A player with a terminal's screens open: the terminal, its machine tabs, and the machine whose
/// screen is open, if one is.
#[derive(Clone, Default)]
struct Tabbed {
    dimension: String,
    pos: [i32; 3],
    machines: Vec<([i32; 3], usize)>,
    at: Option<[i32; 3]>,
}

static TABBED: LazyLock<Mutex<HashMap<u128, Tabbed>>> = LazyLock::new(Default::default);
/// The page of the terminal being opened, and the thread opening it: `screen` is asked on both
/// sides, and only this thread is the server's.
static OPENING: Mutex<Option<(std::thread::ThreadId, u8)>> = Mutex::new(None);

/// The page and the machine tabs, as sent: which tab is lit, then each machine's place in [`MACHINES`].
pub fn encode_tabs(lit: u8, machines: &[u8]) -> Vec<u8> {
    let mut b = vec![lit];
    b.extend_from_slice(machines);
    b
}

fn send_tabs(host: &mut dyn ServerHost, player: u128, bytes: Vec<u8>) {
    if let Some(p) = host.player(player) {
        let _ = p.send_payload(host, &mod_api::PayloadId(TABS_PAYLOAD.into()), mod_api::PayloadBytes(bytes));
    }
}

/// Opens `page` of the terminal at `pos` for `player`.
fn open_page(host: &mut dyn ServerHost, player: u128, level: LevelRef, pos: [i32; 3], page: u8) -> Option<()> {
    let entity = host.block_entity(level, pos)?;
    crate::ensure_slots(host, entity, container().slots);
    let machines: Vec<([i32; 3], usize)> = crate::faces::machines_reaching(host, level, pos)
        .into_iter()
        .filter_map(|(q, block)| Some((q, MACHINES.iter().position(|m| m.0 == block)?)))
        .take(MAX_MACHINES)
        .collect();
    let kinds: Vec<u8> = machines.iter().map(|m| m.1 as u8).collect();
    send_tabs(host, player, encode_tabs(page, &kinds));
    if let Ok(mut o) = OPENING.lock() {
        *o = Some((std::thread::current().id(), page));
    }
    let done = host.player(player).is_some_and(|p| p.open_menu(host, entity).is_ok());
    if let Ok(mut o) = OPENING.lock() {
        *o = None;
    }
    if done {
        let dimension = level.dimension_id().to_owned();
        opened(player, &dimension, pos);
        if let Ok(mut t) = TABBED.lock() {
            t.insert(player, Tabbed { dimension, pos, machines, at: None });
        }
    }
    Some(())
}

/// A press on a tab: another page of the terminal, or a machine's own screen.
fn open_tab(host: &mut dyn ServerHost, player: u128, tab: u32) -> Option<()> {
    let mut t = TABBED.lock().ok()?.get(&player)?.clone();
    let kind = host.player(player)?.container_menu(host)?.kind(host).flatten()?;
    let on_machine = t.at.is_some() && MACHINES.iter().any(|m| m.1 == kind);
    if kind != MENU && !on_machine {
        return None;
    }
    let level = host.player(player)?.level(host)?;
    if level.dimension_id() != t.dimension || crate::block_at(host, level, t.pos).as_deref() != Some(TERMINAL) {
        return None;
    }
    if tab <= u32::from(TOOLS) {
        return open_page(host, player, level, t.pos, tab as u8);
    }
    let (q, kind) = *t.machines.get(tab as usize - 2)?;
    let (block, _, slots) = MACHINES[kind];
    if !crate::is_loaded_at(host, level, q) || crate::block_at(host, level, q).as_deref() != Some(block) {
        crate::action_bar(host, player, "That machine isn't there any more");
        return None;
    }
    let entity = host.block_entity(level, q)?;
    crate::ensure_slots(host, entity, slots().slots);
    let kinds: Vec<u8> = t.machines.iter().map(|m| m.1 as u8).collect();
    t.at = Some(q);
    if let Ok(mut all) = TABBED.lock() {
        all.insert(player, t);
    }
    send_tabs(host, player, encode_tabs(tab as u8, &kinds));
    let _ = host.player(player)?.open_menu(host, entity);
    Some(())
}

/// A machine opened by hand, not by a tab: no tabs on its screen.
pub fn opened_by_hand(host: &mut dyn ServerHost, player: u128) {
    if TABBED.lock().is_ok_and(|mut t| t.remove(&player).is_some()) {
        send_tabs(host, player, Vec::new());
    }
}

/// Whether `eye` is near enough `pos` to use the terminal there.
fn near(eye: [f64; 3], pos: [i32; 3]) -> bool {
    (0..3).map(|i| (eye[i] - f64::from(pos[i]) - 0.5).powi(2)).sum::<f64>() <= 81.0
}

/// Keeps a machine's screen open while its player stands at the terminal whose tab opened it.
pub struct MachineMenu;

#[mod_api::horizon_part]
impl mod_api::MenuPart for MachineMenu {
    fn menu_still_valid(&self, _: &dyn mod_api::LoopContext, event: &mut mod_api::MenuStillValidEvent<'_>) {
        if !event.valid
            && let Ok(t) = TABBED.lock()
            && t.get(&event.player).is_some_and(|t| t.at == Some(event.pos) && near(event.eye, t.pos))
        {
            event.valid = true;
        }
    }
}
/// Shift-clicks from a player's inventory (its slot by `ItemPlace::PlayerSlot`'s numbers) to put away.
static PUT_AWAY: LazyLock<Mutex<Vec<(u128, i32)>>> = LazyLock::new(Default::default);

pub fn encode_act(a: Act) -> Vec<u8> {
    let mut b = Vec::with_capacity(10);
    b.extend_from_slice(&a.generation.to_le_bytes());
    b.extend_from_slice(&a.index.to_le_bytes());
    b.push(a.button);
    b.push(u8::from(a.shift));
    b
}

pub fn decode_act(b: &[u8]) -> Option<Act> {
    if b.len() != 10 {
        return None;
    }
    Some(Act {
        generation: u32::from_le_bytes(b[0..4].try_into().ok()?),
        index: u32::from_le_bytes(b[4..8].try_into().ok()?),
        button: b[8],
        shift: b[9] != 0,
    })
}

pub fn encode_items(generation: u32, entries: &[(String, u64)]) -> Vec<u8> {
    let mut b = Vec::new();
    b.extend_from_slice(&generation.to_le_bytes());
    b.extend_from_slice(&(entries.len() as u32).to_le_bytes());
    for (id, count) in entries {
        let id = &id.as_bytes()[..id.len().min(u16::MAX as usize)];
        b.extend_from_slice(&(id.len() as u16).to_le_bytes());
        b.extend_from_slice(id);
        b.extend_from_slice(&count.to_le_bytes());
    }
    b
}

pub fn decode_items(b: &[u8]) -> Option<(u32, Vec<(String, u64)>)> {
    let mut at = 0usize;
    let mut take = |n: usize| -> Option<&[u8]> {
        let s = b.get(at..at + n)?;
        at += n;
        Some(s)
    };
    let generation = u32::from_le_bytes(take(4)?.try_into().ok()?);
    let n = u32::from_le_bytes(take(4)?.try_into().ok()?) as usize;
    let mut entries = Vec::with_capacity(n.min(MAX_ENTRIES));
    for _ in 0..n.min(MAX_ENTRIES) {
        let len = u16::from_le_bytes(take(2)?.try_into().ok()?) as usize;
        let id = String::from_utf8(take(len)?.to_vec()).ok()?;
        let count = u64::from_le_bytes(take(8)?.try_into().ok()?);
        entries.push((id, count));
    }
    Some((generation, entries))
}

/// A click on a terminal's view, from its player's client.
pub fn receive_act(player: u128, bytes: &[u8]) {
    if let Some(act) = decode_act(bytes)
        && let Ok(mut acts) = ACTS.lock()
        && acts.len() < 256
    {
        acts.push((player, act));
    }
}

fn add(a: [i32; 3], b: [i32; 3]) -> [i32; 3] {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

fn step(d: &str) -> Option<[i32; 3]> {
    Some(match d {
        "north" => [0, 0, -1],
        "south" => [0, 0, 1],
        "west" => [-1, 0, 0],
        "east" => [1, 0, 0],
        _ => return None,
    })
}

/// A double chest's two halves each give the whole chest: the half its other half names it by
/// (the lower position), so it is counted once.
fn chest_key(host: &dyn ServerHost, level: LevelRef, pos: [i32; 3], block: &str) -> [i32; 3] {
    // A Kappa Server's blocks, and joined racks, are one store.
    if let Some(key) = crate::server::key_of(host, level, pos, block) {
        return key;
    }
    if let Some(main) = crate::chests::main_of(host, level, pos, block) {
        return main;
    }
    if !matches!(block, "minecraft:chest" | "minecraft:trapped_chest") {
        return pos;
    }
    let (Some(kind), Some(facing)) = (level.block_property(host, pos, "type"), level.block_property(host, pos, "facing"))
    else {
        return pos;
    };
    // ChestBlock.getConnectedDirection: a left half's other half is clockwise of its facing.
    let clockwise = |f: &str| match f {
        "north" => "east",
        "east" => "south",
        "south" => "west",
        _ => "north",
    };
    let counter = |f: &str| match f {
        "north" => "west",
        "west" => "south",
        "south" => "east",
        _ => "north",
    };
    let other = match kind.as_str() {
        "left" => step(clockwise(&facing)),
        "right" => step(counter(&facing)),
        _ => None,
    };
    other.map(|d| add(pos, d)).map_or(pos, |o| pos.min(o))
}

/// The containers a terminal at `pos` reaches: those its cables touch and those beside it, each
/// once, with the side reached from.
pub fn storages(host: &dyn ServerHost, level: LevelRef, pos: [i32; 3]) -> Vec<([i32; 3], Direction)> {
    let mut found = Vec::new();
    let mut starts = Vec::new();
    for &(d, dir) in &SIDES {
        let q = add(pos, d);
        match crate::block_at(host, level, q).as_deref() {
            Some(b) if !is_air(b) && Pipe::of_block(b).is_none() => found.push((q, pipes::opposite(dir))),
            _ => {}
        }
    }
    starts.extend(pipes::pipes_beside(host, level, Pipe::Cable, pos).into_iter().map(|(q, _)| q));
    found.extend(pipes::network(host, level, Pipe::Cable, &starts));
    found.extend(crate::faces::racks_reaching(host, level, pos));
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for (q, side) in found {
        if q == pos || out.len() >= MAX_STORAGES {
            continue;
        }
        let Some(block) = crate::block_at(host, level, q) else { continue };
        if block == TERMINAL || !seen.insert(chest_key(host, level, q, &block)) {
            continue;
        }
        out.push((q, side));
    }
    out
}

fn is_air(block: &str) -> bool {
    matches!(block, "minecraft:air" | "minecraft:cave_air" | "minecraft:void_air")
}

/// Everything in `storages`, each kind of item (with its components) once with how many.
fn contents(host: &mut dyn ServerHost, level: LevelRef, storages: &[([i32; 3], Direction)]) -> Vec<(ItemResource, u64)> {
    let mut list: Vec<(ItemResource, u64)> = Vec::new();
    let mut by_item: HashMap<String, Vec<usize>> = HashMap::new();
    for &(q, side) in storages {
        let Some(cap) = level.capability(host, &ITEMS, q, Some(side)) else { continue };
        for i in 0..cap.size(host) {
            let Some(resource) = cap.resource(host, i) else { continue };
            let amount = cap.amount(host, i);
            if amount == 0 {
                continue;
            }
            let id = resource.item().id(host);
            let same = by_item.entry(id).or_default();
            match same.iter().copied().find(|&k| list[k].0.matches(resource.as_stack())) {
                Some(k) => list[k].1 += u64::from(amount),
                None if list.len() < MAX_ENTRIES => {
                    same.push(list.len());
                    list.push((resource, u64::from(amount)));
                }
                None => {}
            }
        }
    }
    list
}

/// Puts up to `amount` of `resource` into the network: first beside the same item, then
/// wherever there is room. How much went in.
fn put(host: &mut dyn ServerHost, tx: &Transaction, level: LevelRef, storages: &[([i32; 3], Direction)], resource: &ItemResource, amount: u32) -> u32 {
    let mut left = amount;
    for pass in [true, false] {
        for &(q, side) in storages {
            if left == 0 {
                return amount;
            }
            let Some(cap) = level.capability(host, &ITEMS, q, Some(side)) else { continue };
            if pass {
                for i in 0..cap.size(host) {
                    if left == 0 {
                        break;
                    }
                    if cap.resource(host, i).is_some_and(|r| r.matches(resource.as_stack())) {
                        left -= cap.insert(host, tx, i, resource, left).min(left);
                    }
                }
            } else {
                left -= cap.insert_any(host, tx, resource, left).min(left);
            }
        }
    }
    amount - left
}

/// Takes up to `amount` of `resource` out of the network: how much came out.
fn take(host: &mut dyn ServerHost, tx: &Transaction, level: LevelRef, storages: &[([i32; 3], Direction)], resource: &ItemResource, amount: u32) -> u32 {
    let mut came = 0;
    for &(q, side) in storages {
        if came >= amount {
            break;
        }
        let Some(cap) = level.capability(host, &ITEMS, q, Some(side)) else { continue };
        came += cap.extract_any(host, tx, resource, amount - came).min(amount - came);
    }
    came
}

/// Gives `stack` to `player` as `/give` does (what doesn't fit is dropped for them).
fn give_stack(host: &mut dyn ServerHost, tx: &Transaction, player: u128, resource: &ItemResource, count: u32) -> u32 {
    let mut left = count;
    for existing in [true, false] {
        for slot in (0..9).chain(9..36) {
            if left == 0 {
                return count;
            }
            let place = ItemPlace::PlayerSlot { player, slot };
            let fits = match place.stack(host) {
                Some(now) => existing && resource.matches(&now),
                None => !existing,
            };
            if fits {
                left -= place.insert(host, tx, resource, left).min(left);
            }
        }
    }
    count - left
}

/// A player opened the terminal at `pos`: its items go to them from the next tick.
pub fn opened(player: u128, dimension: &str, pos: [i32; 3]) {
    if let Ok(mut s) = SESSIONS.lock() {
        s.insert(player, Session { dimension: dimension.to_owned(), pos, generation: 0, list: Vec::new(), sent: None, energy: None });
    }
}

/// Whether `player` still has a terminal's menu open.
fn still_open(host: &dyn ServerHost, player: u128) -> bool {
    let Some(p) = host.player(player) else { return false };
    p.container_menu(host).and_then(|m| m.kind(host)).flatten().as_deref() == Some(MENU)
}

/// Each server tick: clicks and shift-clicks done, and the open terminals' lists sent again
/// when they changed (every half second, and after a click).
pub fn tick(host: &mut dyn ServerHost, tick: u64) {
    let acts: Vec<(u128, Act)> = ACTS.lock().map(|mut a| std::mem::take(&mut *a)).unwrap_or_default();
    let put_away: Vec<(u128, i32)> = PUT_AWAY.lock().map(|mut a| std::mem::take(&mut *a)).unwrap_or_default();
    let mut touched: HashSet<u128> = HashSet::new();
    for (player, act) in acts {
        if act.index >= TAB_ACT && act.index != u32::MAX {
            open_tab(host, player, act.index - TAB_ACT);
        } else if click(host, player, act).is_some() {
            touched.insert(player);
        }
    }
    for (player, slot) in put_away {
        if put_away_slot(host, player, slot).is_some() {
            touched.insert(player);
        }
    }
    let players: Vec<u128> = SESSIONS.lock().map(|s| s.keys().copied().collect()).unwrap_or_default();
    for player in players {
        let fresh = SESSIONS.lock().ok().and_then(|s| s.get(&player).map(|x| x.sent.is_none())).unwrap_or(false);
        if fresh || touched.contains(&player) || tick % REFRESH_EVERY == 0 {
            refresh(host, player);
        }
    }
}

fn session_at(player: u128) -> Option<(String, [i32; 3])> {
    SESSIONS.lock().ok()?.get(&player).map(|s| (s.dimension.clone(), s.pos))
}

/// Sends `player` their terminal's list if it changed; forgets them once the terminal is closed.
fn refresh(host: &mut dyn ServerHost, player: u128) {
    if !still_open(host, player) {
        if let Ok(mut s) = SESSIONS.lock() {
            s.remove(&player);
        }
        return;
    }
    let Some((dimension, pos)) = session_at(player) else { return };
    let Some(level) = host.level(&dimension) else { return };
    let energy = crate::terminal_tools::energy_at(host, level, pos);
    let new_energy = SESSIONS.lock().ok().and_then(|mut s| {
        let session = s.get_mut(&player)?;
        (session.energy != Some(energy)).then(|| session.energy = Some(energy))
    });
    if new_energy.is_some()
        && let Some(p) = host.player(player)
    {
        let _ = p.send_payload(host, &mod_api::PayloadId(ENERGY_PAYLOAD.into()), mod_api::PayloadBytes(energy.to_le_bytes().to_vec()));
    }
    let found = storages(host, level, pos);
    let list = contents(host, level, &found);
    let entries: Vec<(String, u64)> = list.iter().map(|(r, n)| (r.item().id(host), *n)).collect();
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    entries.hash(&mut hasher);
    let hash = hasher.finish();
    let generation = {
        let Ok(mut s) = SESSIONS.lock() else { return };
        let Some(session) = s.get_mut(&player) else { return };
        if session.sent == Some(hash) {
            return;
        }
        session.sent = Some(hash);
        session.generation = session.generation.wrapping_add(1);
        session.list = list.into_iter().map(|(r, _)| r).collect();
        session.generation
    };
    if let Some(p) = host.player(player) {
        let _ = p.send_payload(
            host,
            &mod_api::PayloadId(ITEMS_PAYLOAD.into()),
            mod_api::PayloadBytes(encode_items(generation, &entries)),
        );
    }
}

/// A click on the view: put the cursor's stack away, or take the entry clicked.
fn click(host: &mut dyn ServerHost, player: u128, act: Act) -> Option<()> {
    if !still_open(host, player) {
        return None;
    }
    let (dimension, pos) = session_at(player)?;
    let level = host.level(&dimension)?;
    let menu = host.player(player)?.container_menu(host)?;
    let cursor = ItemPlace::PlayerCursor { menu };
    let found = storages(host, level, pos);
    if let Some(held) = cursor.stack(host) {
        // Something on the cursor: it goes in (right-click: one).
        let resource = ItemResource::of(&held);
        let amount = if act.button == 1 { 1 } else { held.count() };
        let _ = host.transaction(|host, tx| {
            let took = cursor.extract(host, tx, &resource, amount);
            let went = put(host, tx, level, &found, &resource, took);
            if went < took {
                cursor.insert(host, tx, &resource, took - went);
            }
            Ok::<_, ()>(())
        });
        return Some(());
    }
    let resource = {
        let s = SESSIONS.lock().ok()?;
        let session = s.get(&player)?;
        if session.generation != act.generation {
            return None;
        }
        session.list.get(act.index as usize)?.clone()
    };
    // Taking needs power: a little for each stack.
    if crate::terminal_tools::energy_at(host, level, pos) < crate::terminal_tools::TAKE_FE {
        crate::action_bar(host, player, "Kappa Terminal: no power");
        return Some(());
    }
    crate::terminal_tools::spend(pos, crate::terminal_tools::TAKE_FE);
    let max = host.max_stack_size(resource.item()).unwrap_or(64).max(1);
    let want = if act.button == 1 && !act.shift { max.div_ceil(2) } else { max };
    let _ = host.transaction(|host, tx| {
        let came = take(host, tx, level, &found, &resource, want);
        let given = if act.shift { give_stack(host, tx, player, &resource, came) } else { cursor.insert(host, tx, &resource, came) };
        if given < came {
            let back = put(host, tx, level, &found, &resource, came - given);
            if back < came - given {
                return Err(());
            }
        }
        Ok(())
    });
    Some(())
}

/// A shift-clicked inventory slot's stack put away into the network.
fn put_away_slot(host: &mut dyn ServerHost, player: u128, slot: i32) -> Option<()> {
    if !still_open(host, player) {
        return None;
    }
    let (dimension, pos) = session_at(player)?;
    let level = host.level(&dimension)?;
    let place = ItemPlace::PlayerSlot { player, slot };
    let stack = place.stack(host)?;
    let resource = ItemResource::of(&stack);
    let found = storages(host, level, pos);
    let _ = host.transaction(|host, tx| {
        let took = place.extract(host, tx, &resource, stack.count());
        let went = put(host, tx, level, &found, &resource, took);
        if went < took {
            place.insert(host, tx, &resource, took - went);
        }
        Ok::<_, ()>(())
    });
    Some(())
}

/// The containers lent to the recipe book and JEI's "+" for the terminal at `pos`.
pub fn recipe_sources(host: &mut dyn ServerHost, event: &mut mod_api::RecipeSourcesEvent<'_>) {
    if event.menu != MENU {
        return;
    }
    let Some(level) = host.player(event.player).and_then(|p| p.level(host)) else { return };
    for (q, _) in storages(host, level, event.pos) {
        event.sources.push(q);
    }
}

pub fn click_block(host: &mut dyn ServerHost, click: &mod_api::BlockClick<'_>) -> Option<()> {
    let player = host.player(click.player)?;
    let level = player.level(host)?;
    if level.block(host, click.pos)?.id(host) != TERMINAL {
        return None;
    }
    if player.is_secondary_use_active(host) == Some(true) && click.stack.is_some() {
        return None;
    }
    if crate::fresh_click(click.player) {
        open_page(host, click.player, level, click.pos, STORE)?;
    }
    Some(())
}

/// A craft from a terminal's grid costs it power (the grid's result is hidden while it has none).
pub fn crafted(host: &dyn ServerHost, player: u128) {
    if still_open(host, player)
        && let Some((_, pos)) = session_at(player)
    {
        crate::terminal_tools::spend(pos, crate::terminal_tools::CRAFT_FE);
    }
}

pub struct TerminalPart;

#[mod_api::horizon_part]
impl BlockPart for TerminalPart {}

#[mod_api::horizon_part]
impl BlockEntityPart for TerminalPart {
    fn block_entity_ticks(&self, _: &dyn mod_api::Host, event: &mut mod_api::BlockEntityTicksEvent<'_>) {
        if event.block == TERMINAL {
            event.ticks = true;
        }
    }

    fn block_entity_tick(&self, host: &mut dyn ServerHost, event: &mut mod_api::BlockEntityTickEvent<'_>) {
        let pos = event.pos;
        let entity = &mut *event.entity;
        if !crate::terminal_tools::tick(host, pos, &mut entity.nbt, &mut entity.items) {
            *event.reply = mod_api::BlockEntityTickReply::Unchanged;
        }
    }

    fn screen(&self, _: &dyn mod_api::Host, event: &mut ScreenEvent<'_>) -> Option<Screen> {
        if event.block != TERMINAL {
            return None;
        }
        let opening = OPENING.lock().ok().and_then(|o| o.filter(|(t, _)| *t == std::thread::current().id()).map(|(_, page)| page));
        Some(screen(opening.unwrap_or_else(|| TABS.lock().map_or(STORE, |t| t.lit))))
    }

    /// A shift-click on the inventory puts that stack away, on this tick's end (the slot can't
    /// be emptied from here); one on the crafting grid goes to the inventory as usual.
    fn menu_quick_move(&self, host: &mut dyn ServerHost, event: &mut MenuQuickMoveEvent<'_>) -> Flow {
        if event.slot < event.container_slots {
            return Flow::Continue;
        }
        let Some(player) = host.players().acting_player() else { return Flow::Continue };
        let k = (event.slot - event.container_slots) as i32;
        // The menu lists the 27 main slots (inventory 9 to 35), then the hotbar (0 to 8).
        let slot = if k < 27 { 9 + k } else { k - 27 };
        if let Ok(mut p) = PUT_AWAY.lock()
            && p.len() < 64
        {
            p.push((player.uuid(), slot));
        }
        Flow::Cancel
    }
}

// ================================ Client ================================

#[derive(Default)]
struct View {
    generation: u32,
    entries: Vec<(String, u64)>,
    search: String,
    focused: bool,
    scroll: usize,
    sort: u8,
    names: HashMap<String, String>,
    pending: Vec<Act>,
}

static VIEW: LazyLock<Mutex<View>> = LazyLock::new(Default::default);

/// The tabs of the terminal whose screen is open, from the server.
struct Tabs {
    shown: bool,
    lit: u8,
    machines: Vec<u8>,
}

static TABS: Mutex<Tabs> = Mutex::new(Tabs { shown: false, lit: STORE, machines: Vec::new() });

pub fn receive_tabs(bytes: &[u8]) {
    if let Ok(mut t) = TABS.lock() {
        t.shown = !bytes.is_empty();
        t.lit = bytes.first().copied().unwrap_or(STORE);
        t.machines = bytes.iter().skip(1).copied().filter(|m| usize::from(*m) < MACHINES.len()).take(MAX_MACHINES).collect();
    }
}

fn tools_page() -> bool {
    TABS.lock().is_ok_and(|t| t.lit == TOOLS)
}

/// Whether `screen` has the tabs: the terminal's own, and a machine's opened from one.
pub fn tabbed(screen: &mod_api::ScreenView<'_>) -> bool {
    TABS.lock().is_ok_and(|t| t.shown) && screen.menu.is_some_and(|m| m == MENU || MACHINES.iter().any(|k| k.1 == m))
}

fn tab_rect(rect: [f32; 4], i: usize) -> [f32; 4] {
    [rect[0] + TAB[0], rect[1] + TAB[1] + TAB_STEP * i as f32, TAB[2], TAB[3]]
}

/// The tabs' icons and names, from the top.
fn tab_list(t: &Tabs) -> Vec<(&'static str, String)> {
    let mut out = vec![("minecraft:crafting_table", "Store and crafting".to_owned()), ("minecraft:anvil", "Charger, furnace and anvil".to_owned())];
    out.extend(t.machines.iter().map(|m| {
        let block = MACHINES[usize::from(*m)].0;
        (block, crate::pipes::title(block))
    }));
    out
}

/// The tabs, down the screen's left side.
pub fn draw_tabs(host: &dyn ClientHost, d: &mut dyn mod_api::DrawContext, rect: [f32; 4], mouse: [f32; 2]) {
    let Ok(t) = TABS.lock() else { return };
    let mut tip = None;
    for (i, (icon, name)) in tab_list(&t).into_iter().enumerate() {
        let r = tab_rect(rect, i);
        let lit = usize::from(t.lit) == i;
        d.fill(r, 0xFF00_0000);
        // The open one runs into the screen.
        let w = if lit { r[2] + 2.0 } else { r[2] - 1.0 };
        d.fill([r[0] + 1.0, r[1] + 1.0, w, r[3] - 2.0], if lit { 0xFFC6_C6C6 } else { 0xFF8B_8B8B });
        d.fill([r[0] + 1.0, r[1] + 1.0, w, 1.0], if lit { 0xFFFF_FFFF } else { 0xFFB0_B0B0 });
        if let Some(s) = stack(host, icon) {
            d.gui_draw_item_with(&s, [r[0] + 3.0, r[1] + 2.0], None);
        }
        if inside(r, mouse) {
            tip = Some(name);
        }
    }
    if let Some(name) = tip {
        let _ = d.gui_tooltip(&[Text::literal(name)], mouse);
    }
}

/// A press on a tab.
pub fn tab_pressed(rect: [f32; 4], mouse: [f32; 2]) -> bool {
    let Ok(t) = TABS.lock() else { return false };
    let Some(i) = (0..tab_list(&t).len()).find(|i| inside(tab_rect(rect, *i), mouse)) else { return false };
    if usize::from(t.lit) != i
        && let Ok(mut v) = VIEW.lock()
        && v.pending.len() < 16
    {
        v.focused = false;
        v.pending.push(Act { generation: 0, index: TAB_ACT + i as u32, button: 0, shift: false });
    }
    true
}
/// The open terminal's power, from the server.
static POWER_SHOWN: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

pub fn receive_energy(bytes: &[u8]) {
    if let Ok(b) = <[u8; 4]>::try_from(bytes) {
        POWER_SHOWN.store(u32::from_le_bytes(b), std::sync::atomic::Ordering::Relaxed);
    }
}

/// The terminal's items, from the server.
pub fn receive_items(bytes: &[u8]) {
    if let Some((generation, entries)) = decode_items(bytes)
        && let Ok(mut v) = VIEW.lock()
    {
        v.generation = generation;
        v.entries = entries;
    }
}

pub fn ours(screen: &mod_api::ScreenView<'_>) -> bool {
    screen.menu == Some(MENU)
}

fn inside(r: [f32; 4], m: [f32; 2]) -> bool {
    m[0] >= r[0] && m[0] < r[0] + r[2] && m[1] >= r[1] && m[1] < r[1] + r[3]
}

fn at(o: [f32; 2], r: [f32; 4]) -> [f32; 4] {
    [o[0] + r[0], o[1] + r[1], r[2], r[3]]
}

fn stack(host: &dyn ClientHost, id: &str) -> Option<ItemStack> {
    ItemStack::new(host.item_key(&mod_api::Identifier::parse(id).ok()?)?, 1)
}

fn name(host: &dyn ClientHost, v: &mut View, id: &str) -> String {
    if let Some(n) = v.names.get(id) {
        return n.clone();
    }
    let n = stack(host, id).map(|s| host.hover_name(&s)).filter(|n| !n.is_empty()).unwrap_or_else(|| id.to_owned());
    v.names.insert(id.to_owned(), n.clone());
    n
}

/// The entries shown, by their place in the server's list: those the search finds, sorted.
fn shown(host: &dyn ClientHost, v: &mut View) -> Vec<usize> {
    let search = v.search.to_lowercase();
    let entries = v.entries.clone();
    let mut keep: Vec<(usize, String)> = Vec::new();
    for (i, (id, _)) in entries.iter().enumerate() {
        let n = name(host, v, id);
        let hit = match search.strip_prefix('@') {
            Some(m) => id.split(':').next().unwrap_or("").contains(m),
            None => search.is_empty() || n.to_lowercase().contains(&search) || id.contains(&search),
        };
        if hit {
            keep.push((i, n));
        }
    }
    match v.sort {
        1 => keep.sort_by(|a, b| a.1.to_lowercase().cmp(&b.1.to_lowercase())),
        2 => keep.sort_by(|a, b| entries[a.0].0.cmp(&entries[b.0].0)),
        _ => keep.sort_by(|a, b| entries[b.0].1.cmp(&entries[a.0].1).then_with(|| a.1.cmp(&b.1))),
    }
    keep.into_iter().map(|(i, _)| i).collect()
}

fn max_scroll(n: usize) -> usize {
    n.div_ceil(COLS).saturating_sub(ROWS)
}

/// A count as Refined Storage shows it: 1.2K, 34M.
pub fn short_count(n: u64) -> String {
    match n {
        0..=9_999 => n.to_string(),
        10_000..=999_999 => format!("{}K", n / 1_000),
        1_000_000..=999_999_999 => format!("{}M", n / 1_000_000),
        _ => format!("{}B", n / 1_000_000_000),
    }
}

fn sort_label(sort: u8) -> &'static str {
    match sort {
        1 => "A",
        2 => "@",
        _ => "#",
    }
}

fn frame(d: &mut dyn mod_api::DrawContext, x: f32, y: f32, w: f32, h: f32) {
    d.fill([x - 1.0, y - 1.0, w + 2.0, h + 2.0], 0xFF37_3737);
    d.fill([x, y, w + 1.0, h + 1.0], 0xFFFF_FFFF);
    d.fill([x, y, w, h], 0xFF8B_8B8B);
}

/// The tooltip `draw` found, drawn after the screen's contents (`draw_tip`).
static TIP: Mutex<Option<(Vec<Text>, [f32; 2])>> = Mutex::new(None);

/// The tooltip, drawn last. The rest is drawn behind the screen's contents (`draw`), so JEI's
/// recipes, drawn over those, stay on top of the terminal's store.
pub fn draw_tip(d: &mut dyn mod_api::DrawContext) {
    if let Some((lines, at)) = TIP.lock().ok().and_then(|mut t| t.take()) {
        let _ = d.gui_tooltip(&lines, at);
    }
}

pub fn draw(host: &dyn ClientHost, d: &mut dyn mod_api::DrawContext, rect: [f32; 4], mouse: [f32; 2]) {
    let Ok(mut v) = VIEW.lock() else { return };
    let o = [rect[0], rect[1]];
    let list = shown(host, &mut v);
    v.scroll = v.scroll.min(max_scroll(list.len()));
    let mut tip: Option<Vec<Text>> = None;
    for r in 0..ROWS {
        for c in 0..COLS {
            let (x, y) = (o[0] + GRID[0] + 18.0 * c as f32, o[1] + GRID[1] + 18.0 * r as f32);
            frame(d, x, y, 16.0, 16.0);
            let k = (v.scroll + r) * COLS + c;
            let Some(&i) = list.get(k) else { continue };
            let (id, count) = v.entries[i].clone();
            if let Some(s) = stack(host, &id) {
                let label = (count > 1).then(|| short_count(count));
                d.gui_draw_item_with(&s, [x, y], label.as_deref());
            }
            if inside([x, y, 16.0, 16.0], mouse) {
                d.fill([x, y, 16.0, 16.0], 0x80FF_FFFF);
                let n = name(host, &mut v, &id);
                tip = Some(vec![Text::literal(n), Text::literal(format!("{count} stored"))]);
            }
        }
    }
    // The search box, and the sort button beside it.
    let s = at(o, SEARCH);
    d.fill([s[0] - 1.0, s[1] - 1.0, s[2] + 2.0, s[3] + 2.0], if v.focused { 0xFFFF_FFFF } else { 0xFFA0_A0A0 });
    d.fill(s, 0xFF00_0000);
    let text = if v.search.is_empty() && !v.focused {
        ("Search...".to_owned(), 0xFF70_7070)
    } else {
        (format!("{}{}", v.search, if v.focused { "_" } else { "" }), 0xFFE0_E0E0)
    };
    d.text(&text.0, [s[0] + 2.0, s[1] + 2.0], text.1, false);
    let b = at(o, SORT);
    let hover = inside(b, mouse);
    d.fill([b[0] - 1.0, b[1] - 1.0, b[2] + 2.0, b[3] + 2.0], 0xFF00_0000);
    d.fill(b, if hover { 0xFF7E_88BF } else { 0xFF6F_6F6F });
    let label = sort_label(v.sort);
    let w = d.text_width(label);
    d.text(label, [b[0] + (b[2] - w) / 2.0, b[1] + 2.0], 0xFFFF_FFFF, true);
    if hover {
        let by = match v.sort {
            1 => "Sorted by name",
            2 => "Sorted by mod",
            _ => "Sorted by count",
        };
        tip = Some(vec![Text::literal(by)]);
    }
    // The scroll bar.
    let bar = at(o, BAR);
    d.fill(bar, 0xFF37_3737);
    let most = max_scroll(list.len());
    let thumb_h = 15.0;
    let ty = if most == 0 { 0.0 } else { (bar[3] - thumb_h) * v.scroll as f32 / most as f32 };
    d.fill([bar[0] + 1.0, bar[1] + ty, bar[2] - 2.0, thumb_h], if most == 0 { 0xFF6F_6F6F } else { 0xFFC6_C6C6 });
    drop(v);
    let tools_shown = tools_page();
    let arrow = |d: &mut dyn mod_api::DrawContext, ax: f32, ay: f32| {
        d.fill([ax, ay + 3.0, 16.0, 3.0], 0xFF8B_8B8B);
        for i in 0..5 {
            let fi = i as f32;
            d.fill([ax + 16.0 + fi, ay + fi - 1.0, 1.0, 11.0 - 2.0 * fi], 0xFF8B_8B8B);
        }
    };
    if !tools_shown {
        arrow(d, o[0] + 90.0, o[1] + RESULT[1] + 4.0);
    }
    // Its power: a bar left of the grid, and the store dimmed while there is none.
    let energy = POWER_SHOWN.load(std::sync::atomic::Ordering::Relaxed);
    let p = at(o, POWER);
    d.fill([p[0] - 1.0, p[1] - 1.0, p[2] + 2.0, p[3] + 2.0], 0xFF37_3737);
    d.fill(p, 0xFF10_1810);
    let full = (p[3] * energy.min(crate::terminal_tools::CAPACITY) as f32 / crate::terminal_tools::CAPACITY as f32).round();
    if full > 0.0 {
        d.fill([p[0], p[1] + p[3] - full, p[2], full], 0xFF36_E38A);
    }
    let fe = |n: u32| crate::gui_kit::fe(u64::from(n));
    if inside(p, mouse) {
        tip = Some(vec![
            Text::literal(format!("{} / {} FE", fe(energy), fe(crate::terminal_tools::CAPACITY))),
            Text::literal("Energy pipes fill it"),
        ]);
    }
    if energy < crate::terminal_tools::TAKE_FE {
        let g = at(o, [GRID[0], GRID[1], 18.0 * COLS as f32 - 2.0, 18.0 * ROWS as f32 - 2.0]);
        d.fill(g, 0xB000_0000);
        let line = "No power";
        let w = d.text_width(line);
        d.text(line, [g[0] + (g[2] - w) / 2.0, g[1] + g[3] / 2.0 - 4.0], 0xFFFF_5555, true);
    }
    if tools_shown {
        // The furnace's row and the anvil's, each with its icon.
        arrow(d, o[0] + SMELT_IN_AT[0] + 28.0, o[1] + SMELT_IN_AT[1] + 4.0);
        let (px, py) = (o[0] + ANVIL_LEFT_AT[0] + 18.0, o[1] + ANVIL_LEFT_AT[1] + 7.0);
        d.fill([px, py, 8.0, 2.0], 0xFF8B_8B8B);
        d.fill([px + 3.0, py - 3.0, 2.0, 8.0], 0xFF8B_8B8B);
        d.fill([o[0] + ANVIL_RIGHT_AT[0] + 20.0, py, 10.0, 2.0], 0xFF8B_8B8B);
        for (icon, spot) in [("minecraft:furnace", SMELT_IN_AT), ("minecraft:anvil", ANVIL_LEFT_AT)] {
            if let Some(s) = stack(host, icon) {
                d.gui_draw_item_with(&s, [o[0] + spot[0] - 22.0, o[1] + spot[1]], None);
            }
        }
    }
    let tools: [([f32; 2], &str, String); 6] = [
        (CHARGE_AT, "Charge slot", "Fills a powered item from the terminal".to_owned()),
        (SMELT_IN_AT, "Energy furnace", format!("{} FE an item, {} a tick", fe(crate::terminal_tools::SMELT_FE), crate::terminal_tools::SMELT_PER_TICK)),
        (SMELT_OUT_AT, "Energy furnace: out", String::new()),
        (ANVIL_LEFT_AT, "Anvil: the item", "Repairs and enchants on power, not levels".to_owned()),
        (ANVIL_RIGHT_AT, "Anvil: book, the same item or its material", format!("{} FE a job, {} more a level", fe(crate::terminal_tools::ANVIL_FE), fe(crate::terminal_tools::ANVIL_FE_PER_LEVEL))),
        (ANVIL_OUT_AT, "Anvil: result", String::new()),
    ];
    if tools_shown && tip.is_none() {
        for (spot, name, more) in tools {
            if inside(at(o, [spot[0] - 1.0, spot[1] - 1.0, 18.0, 18.0]), mouse) {
                let mut lines = vec![Text::literal(name)];
                if !more.is_empty() {
                    lines.push(Text::literal(more));
                }
                tip = Some(lines);
            }
        }
    }
    if let Ok(mut t) = TIP.lock() {
        *t = tip.map(|lines| (lines, mouse));
    }
}

/// A press on the terminal's screen: true when it was on the view, the search or the sort.
pub fn pressed(host: &dyn ClientHost, rect: [f32; 4], mouse: [f32; 2], button: i32, shift: bool) -> bool {
    let Ok(mut v) = VIEW.lock() else { return false };
    let o = [rect[0], rect[1]];
    if inside(at(o, SEARCH), mouse) {
        v.focused = true;
        if button == 1 {
            v.search.clear();
            v.scroll = 0;
        }
        return true;
    }
    v.focused = false;
    if inside(at(o, SORT), mouse) {
        v.sort = (v.sort + 1) % 3;
        return true;
    }
    let bar = at(o, BAR);
    let list = shown(host, &mut v);
    if inside(bar, mouse) {
        let most = max_scroll(list.len());
        v.scroll = (((mouse[1] - bar[1]) / bar[3]) * (most as f32 + 1.0)).floor().clamp(0.0, most as f32) as usize;
        return true;
    }
    let grid = [o[0] + GRID[0], o[1] + GRID[1], 18.0 * COLS as f32, 18.0 * ROWS as f32];
    if !inside(grid, mouse) || !matches!(button, 0 | 1) {
        return false;
    }
    let c = ((mouse[0] - grid[0]) / 18.0) as usize;
    let r = ((mouse[1] - grid[1]) / 18.0) as usize;
    let k = (v.scroll + r) * COLS + c;
    let index = list.get(k).map_or(u32::MAX, |&i| i as u32);
    let act = Act { generation: v.generation, index, button: button as u8, shift };
    if v.pending.len() < 16 {
        v.pending.push(act);
    }
    true
}

pub fn scrolled(rect: [f32; 4], mouse: [f32; 2], by: f64) -> bool {
    let Ok(mut v) = VIEW.lock() else { return false };
    let area = [rect[0] + GRID[0], rect[1] + GRID[1], BAR[0] + BAR[2] - GRID[0], 18.0 * ROWS as f32];
    if !inside(area, mouse) || by == 0.0 {
        return false;
    }
    if by > 0.0 {
        v.scroll = v.scroll.saturating_sub(1);
    } else {
        v.scroll += 1; // Clamped when drawn.
    }
    true
}

/// A character typed: into the search, if it has the focus.
pub fn typed(c: char) -> bool {
    let Ok(mut v) = VIEW.lock() else { return false };
    if !v.focused {
        return false;
    }
    if !c.is_control() && v.search.chars().count() < 32 {
        v.search.push(c);
        v.scroll = 0;
    }
    true
}

/// A key pressed: the search's, if it has the focus (Escape still closes the screen).
pub fn key(key: &str) -> bool {
    let Ok(mut v) = VIEW.lock() else { return false };
    if !v.focused {
        return false;
    }
    match key {
        "key.keyboard.escape" => {
            v.focused = false;
            return false;
        }
        "key.keyboard.backspace" => {
            v.search.pop();
            v.scroll = 0;
        }
        "key.keyboard.enter" | "key.keyboard.keypad.enter" => v.focused = false,
        _ => {}
    }
    true
}

/// The clicks to send, on the client's tick.
pub fn client_tick(host: &mut dyn ClientHost) {
    let acts: Vec<Act> = VIEW.lock().map(|mut v| std::mem::take(&mut v.pending)).unwrap_or_default();
    for act in acts {
        let _ = host.send_payload_to_server(&mod_api::PayloadId(ACT_PAYLOAD.into()), mod_api::PayloadBytes(encode_act(act)));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn acts_and_item_lists_cross_the_wire_unchanged() {
        let act = Act { generation: 7, index: 41, button: 1, shift: true };
        assert_eq!(decode_act(&encode_act(act)), Some(act));
        let entries = vec![("minecraft:stone".to_owned(), 12_345u64), ("kappa_tech:kappa_alloy".to_owned(), 1)];
        assert_eq!(decode_items(&encode_items(3, &entries)), Some((3, entries)));
        assert_eq!(decode_items(&[1, 2, 3]), None);
    }

    #[test]
    fn tabs_reach_the_client_and_their_clicks_are_not_entries() {
        receive_tabs(&encode_tabs(TOOLS, &[1, 0, 99]));
        {
            let t = TABS.lock().unwrap();
            assert!(t.shown && t.lit == TOOLS && t.machines == [1, 0]);
            assert_eq!(tab_list(&t).len(), 4);
        }
        receive_tabs(&[]);
        assert!(!TABS.lock().unwrap().shown);
        assert!(MAX_ENTRIES < TAB_ACT as usize && TAB_ACT as usize + 2 + MAX_MACHINES < u32::MAX as usize);
        assert!(near([0.5, 1.6, 4.0], [0, 0, 0]) && !near([0.5, 1.6, 40.0], [0, 0, 0]));
    }

    #[test]
    fn counts_shorten_as_refined_storage_shows_them() {
        assert_eq!(short_count(64), "64");
        assert_eq!(short_count(12_345), "12K");
        assert_eq!(short_count(3_400_000), "3M");
    }

    #[test]
    fn each_page_shows_its_own_slots_clear_of_the_power_bar_and_the_inventory() {
        let (store, tools) = (screen(STORE), screen(TOOLS));
        for s in [&store, &tools] {
            assert_eq!(s.slots.len(), crate::terminal_tools::SLOTS);
            let shown: Vec<[f32; 2]> = s.slots.iter().flatten().copied().collect();
            for (i, a) in shown.iter().enumerate() {
                assert!(a[0] > POWER[0] + POWER[2] && a[0] + 17.0 <= s.width, "{a:?}");
                assert!(a[1] >= CRAFT[1] && a[1] + 17.0 <= INVENTORY_Y - 10.0, "{a:?}");
                assert!(shown[i + 1..].iter().all(|b| (a[0] - b[0]).abs() >= 18.0 || (a[1] - b[1]).abs() >= 18.0));
            }
        }
        // Every slot is on one page only.
        assert!(store.slots.iter().zip(&tools.slots).all(|(a, b)| a.is_some() != b.is_some()));
        assert_eq!(store.slots[9], Some(RESULT));
        assert!(POWER[1] + POWER[3] <= INVENTORY_Y - 10.0);
        // The view ends above the crafting grid.
        assert!(GRID[1] + 18.0 * ROWS as f32 <= CRAFT[1] - 1.0);
        assert_eq!(max_scroll(45), 0);
        assert_eq!(max_scroll(46), 1);
    }
}
