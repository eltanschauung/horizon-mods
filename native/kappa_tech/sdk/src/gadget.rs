//! The Building Gadget, ported from Building Gadgets 2 (Direwolf20 and the Building Gadgets
//! contributors, MIT) and recoloured for Kappa Tech.
//!
//! As upstream: sneak + right-click a block to pick it; right-click to build it, as far as 32
//! blocks away, in the gadget's mode (Build to Me, Grid, Horizontal Row, Horizontal Wall,
//! Stairs, Surface, Vertical Column, Vertical Wall) and range (1 to 15). Every block placed takes
//! one of that block from the inventory (none in creative) and 50 FE from the gadget, which holds
//! 500,000 FE and charges in any FE charger. The keys: G the gadget's menu (modes, range, place
//! on top, fuzzy, undo, anchor), R the range, U undo (the last 10 builds), H the anchor (it keeps
//! the blocks shown and builds them wherever you then look). A ghost of what will be built is
//! drawn where you look.
//!
//! Upstream builds block by block with an animation, draws the real block as the ghost and can
//! bind to a chest; here blocks go down at once, the ghost is a tinted box, and the gadget takes
//! from your own inventory only.

use std::collections::HashMap;
use std::sync::{LazyLock, Mutex};

use mod_api::{Compound, Hand, Host, HostBlockStates, ItemPlace, ItemStack, LevelRef, MenuReplace, ServerHost, SoundSource, Tag, Text};

pub const GADGET: &str = "kappa_tech:building_gadget";
/// FE the gadget holds, and spends on each block (upstream's defaults).
pub const CAPACITY: u32 = 500_000;
pub const COST: u32 = 50;
/// FE a charger can put in each call.
const RATE: u32 = 50_000;
/// How far it builds (upstream's `rayTraceRange`).
pub const REACH: f64 = 32.0;
pub const MAX_RANGE: i32 = 15;
const UNDO_KEEP: usize = 10;
/// The keys, and what the client sends for them.
pub const KEY_PAYLOAD: &str = "kappa_tech:gadget_key";
pub const KEYS: [(&str, &str, &str); 4] = [
    ("gadget_menu", "key.keyboard.g", "key.kappa_tech.gadget_menu"),
    ("gadget_range", "key.keyboard.r", "key.kappa_tech.gadget_range"),
    ("gadget_undo", "key.keyboard.u", "key.kappa_tech.gadget_undo"),
    ("gadget_anchor", "key.keyboard.h", "key.kappa_tech.gadget_anchor"),
];

const ENERGY: &str = "energy";
const STATE: &str = "bg_state";
const MODE: &str = "bg_mode";
const RANGE: &str = "bg_range";
const TOP: &str = "bg_top";
const FUZZY: &str = "bg_fuzzy";
const ANCHOR: &str = "bg_anchor";
const UNDO: &str = "bg_undo";

// ---- The modes, as upstream collects them ----

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    BuildToMe,
    Grid,
    HorizontalRow,
    HorizontalWall,
    Stairs,
    Surface,
    VerticalColumn,
    VerticalWall,
}

/// Upstream's order (by id).
pub const MODES: [Mode; 8] = [
    Mode::BuildToMe,
    Mode::Grid,
    Mode::HorizontalRow,
    Mode::HorizontalWall,
    Mode::Stairs,
    Mode::Surface,
    Mode::VerticalColumn,
    Mode::VerticalWall,
];

impl Mode {
    pub fn name(self) -> &'static str {
        match self {
            Mode::BuildToMe => "Build to Me",
            Mode::Grid => "Grid",
            Mode::HorizontalRow => "Horizontal Row",
            Mode::HorizontalWall => "Horizontal Wall",
            Mode::Stairs => "Stairs",
            Mode::Surface => "Surface",
            Mode::VerticalColumn => "Vertical Column",
            Mode::VerticalWall => "Vertical Wall",
        }
    }

    /// The item that stands for it in the gadget's menu.
    fn icon(self) -> &'static str {
        match self {
            Mode::BuildToMe => "minecraft:ender_pearl",
            Mode::Grid => "minecraft:iron_bars",
            Mode::HorizontalRow => "minecraft:rail",
            Mode::HorizontalWall => "minecraft:smooth_stone_slab",
            Mode::Stairs => "minecraft:oak_stairs",
            Mode::Surface => "minecraft:grass_block",
            Mode::VerticalColumn => "minecraft:end_rod",
            Mode::VerticalWall => "minecraft:stone_bricks",
        }
    }

    fn index(self) -> i32 {
        MODES.iter().position(|m| *m == self).unwrap_or(0) as i32
    }

    fn of(i: i32) -> Self {
        MODES.get(i.max(0) as usize).copied().unwrap_or(Mode::BuildToMe)
    }
}

/// The builder, as the modes read them.
#[derive(Clone, Copy, Debug)]
pub struct Who {
    /// The block the player stands in.
    pub block: [i32; 3],
    pub y: f64,
    pub eye_y: f64,
    /// The way they face, flat (`player.getDirection()`).
    pub facing: [i32; 3],
}

fn add(a: [i32; 3], b: [i32; 3]) -> [i32; 3] {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

fn times(d: [i32; 3], n: i32) -> [i32; 3] {
    [d[0] * n, d[1] * n, d[2] * n]
}

fn axis(d: [i32; 3]) -> usize {
    if d[0] != 0 { 0 } else if d[1] != 0 { 1 } else { 2 }
}

/// The flat way a yaw faces (`Direction.fromYRot`): south, west, north, east.
pub fn facing(yaw: f32) -> [i32; 3] {
    match ((f64::from(yaw) / 90.0 + 0.5).floor() as i64).rem_euclid(4) {
        0 => [0, 0, 1],
        1 => [-1, 0, 0],
        2 => [0, 0, -1],
        _ => [1, 0, 0],
    }
}

/// Upstream's `MagicHelpers.invertOnFace`.
fn invert_on_face(face: [i32; 3], value: i32) -> i32 {
    if face == [0, 0, -1] || face == [0, -1, 0] || face == [-1, 0, 0] { -value } else { value }
}

/// The places `mode` builds when `face` of the block at `start` is hit. `ok` says whether a
/// block may go at a place (in the world, and only air, water or plants there); `block` is what
/// stands at a place, for Surface.
#[allow(clippy::too_many_arguments)]
pub fn collect(
    mode: Mode,
    face: [i32; 3],
    start: [i32; 3],
    who: &Who,
    range: i32,
    top: bool,
    fuzzy: bool,
    ok: &mut dyn FnMut([i32; 3]) -> bool,
    block: &mut dyn FnMut([i32; 3]) -> Option<String>,
) -> Vec<[i32; 3]> {
    let mut out = Vec::new();
    fn take(ok: &mut dyn FnMut([i32; 3]) -> bool, p: [i32; 3], out: &mut Vec<[i32; 3]>) {
        if ok(p) {
            out.push(p);
        }
    }
    let up_face = face[1] != 0;
    match mode {
        Mode::BuildToMe => {
            let a = axis(face);
            let start_coord = start[a];
            let player_coord = if a == 1 { if top { who.eye_y.floor() as i32 } else { who.block[1] } } else { who.block[a] };
            let difference = (start_coord - player_coord).abs().clamp(0, 32);
            for i in 1..difference {
                take(ok, add(start, times(face, i)), &mut out);
            }
        }
        Mode::Grid => {
            let range = range + 1;
            let at = if top { add(start, [0, 1, 0]) } else { start };
            let step = ((range - 2) % 6) + 2;
            for x in (range * -7 / 5)..=(range * 7 / 5) {
                for z in (range * -7 / 5)..=(range * 7 / 5) {
                    if x % step != 0 || z % step != 0 {
                        continue;
                    }
                    take(ok, [at[0] + x, at[1], at[2] + z], &mut out);
                }
            }
        }
        Mode::HorizontalRow => {
            let at = if top { add(start, [0, 1, 0]) } else { start };
            let side = if up_face { who.facing } else { times(face, -1) };
            for i in 0..range {
                take(ok, add(at, times(side, i)), &mut out);
            }
        }
        Mode::HorizontalWall => {
            let half = range / 2;
            if up_face {
                for i in -half..=half {
                    for j in -half..=half {
                        take(ok, [start[0] - i, start[1] + i32::from(top), start[2] + j], &mut out);
                    }
                }
            } else {
                let a = axis(face);
                for i in 1..=range {
                    for j in -half..=half {
                        let value = invert_on_face(face, i);
                        if ok(add(start, times(face, i))) {
                            let coord =
                                if a == 0 { [start[0] + value, start[1], start[2] + j] } else { [start[0] + j, start[1], start[2] + value] };
                            take(ok, coord, &mut out);
                        }
                    }
                }
            }
        }
        Mode::Stairs => {
            let side = if up_face { times(who.facing, -1) } else { face };
            for i in 0..range {
                let mut shift = (i + 1) * if face == [1, 0, 0] || face == [0, 0, 1] { 1 } else { -1 };
                if f64::from(start[1]) < who.y && !up_face {
                    let x = axis(face) == 0;
                    let coord = [
                        start[0] + if x { shift } else { 0 },
                        start[1] + if top { -i } else { -(i + 1) },
                        start[2] + if x { 0 } else { shift },
                    ];
                    take(ok, coord, &mut out);
                    continue;
                }
                shift = i * if side == [1, 0, 0] || side == [0, 0, 1] { -1 } else { 1 };
                if f64::from(start[1]) < who.y - 2.0 {
                    shift = -shift;
                }
                let dy = (if f64::from(start[1]) > who.y + 1.0 { -i } else { i }) + i32::from(top);
                let coord = [
                    start[0] + if axis(side) == 0 { shift } else { 0 },
                    start[1] + dy,
                    start[2] + if axis(side) == 2 { shift } else { 0 },
                ];
                take(ok, coord, &mut out);
            }
        }
        Mode::Surface => {
            let bound = range / 2;
            let looked = block(start);
            let at = add(start, face);
            let a = axis(face);
            for u in -bound..=bound {
                for v in -bound..=bound {
                    let p = match a {
                        1 => [at[0] + u, at[1], at[2] + v],
                        2 => [at[0] + u, at[1] + v, at[2]],
                        _ => [at[0], at[1] + u, at[2] + v],
                    };
                    let below = block(add(p, times(face, -1)));
                    let fits = if fuzzy { below.as_deref().is_some_and(|b| !is_air(b)) } else { below.is_some() && below == looked };
                    if fits {
                        take(ok, p, &mut out);
                    }
                }
            }
        }
        Mode::VerticalColumn => {
            let half = range / 2;
            if up_face {
                for i in 1..=range {
                    take(ok, add(start, times(face, i)), &mut out);
                }
            } else {
                for i in -half..=half {
                    take(ok, add(start, [0, i, 0]), &mut out);
                }
            }
        }
        Mode::VerticalWall => {
            let size = range / 2;
            let side = if up_face { axis(times(who.facing, -1)) } else { axis(face) };
            let (y0, y1) = if up_face {
                (start[1] + 1, start[1] + (range - 1) * if face[1] < 0 { -1 } else { 1 } + 1)
            } else {
                (start[1] - size, start[1] + size)
            };
            let (dx, dz) = (if side == 2 { size } else { 0 }, if side == 0 { size } else { 0 });
            for x in (start[0] - dx)..=(start[0] + dx) {
                for y in y0.min(y1)..=y0.max(y1) {
                    for z in (start[2] - dz)..=(start[2] + dz) {
                        take(ok, [x, y, z], &mut out);
                    }
                }
            }
        }
    }
    out
}

fn is_air(id: &str) -> bool {
    let id = id.split('[').next().unwrap_or(id);
    matches!(id, "minecraft:air" | "minecraft:cave_air" | "minecraft:void_air")
}

/// A face as the way out of it.
pub fn normal(face: mod_api::BlockFace) -> [i32; 3] {
    match face {
        mod_api::BlockFace::Down => [0, -1, 0],
        mod_api::BlockFace::Up => [0, 1, 0],
        mod_api::BlockFace::North => [0, 0, -1],
        mod_api::BlockFace::South => [0, 0, 1],
        mod_api::BlockFace::West => [-1, 0, 0],
        _ => [1, 0, 0],
    }
}

// ---- What the gadget keeps (its custom data) ----

#[derive(Clone, Debug, PartialEq)]
pub struct Settings {
    pub energy: u32,
    pub state: Option<String>,
    pub mode: Mode,
    pub range: i32,
    pub top: bool,
    pub fuzzy: bool,
    pub anchor: Vec<[i32; 3]>,
}

impl Default for Settings {
    fn default() -> Self {
        Self { energy: 0, state: None, mode: Mode::BuildToMe, range: 1, top: false, fuzzy: false, anchor: Vec::new() }
    }
}

fn key<K: From<&'static str>>(_: &std::collections::BTreeMap<K, Tag>, k: &'static str) -> K {
    k.into()
}

fn get<'a>(data: &'a Compound, k: &'static str) -> Option<&'a Tag> {
    data.get(&key(data, k))
}

fn int(data: &Compound, key: &'static str) -> Option<i32> {
    match get(data, key) {
        Some(Tag::Int(v)) => Some(*v),
        Some(Tag::Byte(v)) => Some(i32::from(*v)),
        _ => None,
    }
}

fn places(data: &Compound, key: &'static str) -> Vec<[i32; 3]> {
    match get(data, key) {
        Some(Tag::IntArray(v)) => v.chunks_exact(3).map(|c| [c[0], c[1], c[2]]).collect(),
        _ => Vec::new(),
    }
}

fn flat(list: &[[i32; 3]]) -> Tag {
    Tag::IntArray(list.iter().flatten().copied().collect())
}

impl Settings {
    pub fn read(data: &Compound) -> Self {
        Self {
            energy: int(data, ENERGY).map_or(0, |v| v.max(0) as u32).min(CAPACITY),
            state: match get(data, STATE) {
                Some(Tag::String(s)) => Some(s.to_string_lossy()).filter(|s| !s.is_empty()),
                _ => None,
            },
            mode: Mode::of(int(data, MODE).unwrap_or(0)),
            range: int(data, RANGE).unwrap_or(1).clamp(1, MAX_RANGE),
            top: int(data, TOP).unwrap_or(0) != 0,
            fuzzy: int(data, FUZZY).unwrap_or(0) != 0,
            anchor: places(data, ANCHOR),
        }
    }

    pub fn write(&self, data: &mut Compound) {
        data.insert(ENERGY.into(), Tag::Int(self.energy.min(CAPACITY) as i32));
        match &self.state {
            Some(s) => data.insert(STATE.into(), Tag::String(s.as_str().into())),
            None => data.remove(&key(data, STATE)),
        };
        data.insert(MODE.into(), Tag::Int(self.mode.index()));
        data.insert(RANGE.into(), Tag::Int(self.range));
        data.insert(TOP.into(), Tag::Byte(i8::from(self.top)));
        data.insert(FUZZY.into(), Tag::Byte(i8::from(self.fuzzy)));
        if self.anchor.is_empty() {
            data.remove(&key(data, ANCHOR));
        } else {
            data.insert(ANCHOR.into(), flat(&self.anchor));
        }
    }
}

/// One build to undo: where, what, and the places.
#[derive(Clone, Debug, PartialEq)]
pub struct Build {
    pub dim: String,
    pub state: String,
    pub places: Vec<[i32; 3]>,
}

fn undo_list(data: &Compound) -> Vec<Build> {
    let Some(Tag::List(list)) = get(data, UNDO) else { return Vec::new() };
    list.iter()
        .filter_map(|t| {
            let Tag::Compound(c) = t else { return None };
            let text = |key| match get(c, key) {
                Some(Tag::String(s)) => Some(s.to_string_lossy()),
                _ => None,
            };
            Some(Build { dim: text("dim")?, state: text("state")?, places: places(c, "places") })
        })
        .collect()
}

fn set_undo_list(data: &mut Compound, list: &[Build]) {
    let tags = list
        .iter()
        .map(|b| {
            let mut c = Compound::new();
            c.insert("dim".into(), Tag::String(b.dim.as_str().into()));
            c.insert("state".into(), Tag::String(b.state.as_str().into()));
            c.insert("places".into(), flat(&b.places));
            Tag::Compound(c)
        })
        .collect();
    data.insert(UNDO.into(), Tag::List(tags));
}

/// A stack's custom data.
pub fn data_of(stack: &ItemStack) -> Compound {
    stack
        .components()
        .and_then(|c| match c.as_nbt().get(&"minecraft:custom_data".into()) {
            Some(Tag::Compound(d)) => Some(d.clone()),
            _ => None,
        })
        .unwrap_or_default()
}

fn with_data(mut stack: ItemStack, data: Compound) -> ItemStack {
    let mut patch = Compound::new();
    patch.insert("minecraft:custom_data".into(), Tag::Compound(data));
    let _ = stack.apply_components(&patch);
    stack
}

/// The gadget's energy, as the game's item energy: chargers fill it.
pub struct GadgetEnergy {
    item: mod_api::ItemComponentHandler,
}

impl GadgetEnergy {
    pub fn new(place: ItemPlace) -> Option<Self> {
        let component = mod_api::ComponentId::new("minecraft:custom_data")?;
        Some(Self { item: mod_api::ItemComponentHandler::new(place, component) })
    }

    fn data(&self, host: &mut dyn ServerHost) -> Compound {
        match self.item.read(host) {
            Some(Tag::Compound(c)) => c,
            _ => Compound::default(),
        }
    }

    fn set(&self, host: &mut dyn ServerHost, tx: &mod_api::Transaction, energy: u32, moved: u32) -> u32 {
        let mut data = self.data(host);
        data.insert(ENERGY.into(), Tag::Int(energy.min(CAPACITY) as i32));
        if self.item.write(host, tx, Some(Tag::Compound(data))) { moved } else { 0 }
    }
}

impl mod_api::EnergyHandler for GadgetEnergy {
    fn amount(&self, host: &mut dyn ServerHost) -> u32 {
        Settings::read(&self.data(host)).energy
    }
    fn capacity(&self, _: &mut dyn ServerHost) -> u32 {
        CAPACITY
    }
    fn insert(&self, host: &mut dyn ServerHost, tx: &mod_api::Transaction, amount: u32) -> u32 {
        let held = self.amount(host);
        match amount.min(RATE).min(CAPACITY.saturating_sub(held)) {
            0 => 0,
            went => self.set(host, tx, held + went, went),
        }
    }
    fn extract(&self, _: &mut dyn ServerHost, _: &mod_api::Transaction, _: u32) -> u32 {
        0
    }
}

/// The gadget's tooltip.
pub fn item_lines(stack: &ItemStack) -> Vec<String> {
    let s = Settings::read(&data_of(stack));
    let block = s.state.as_deref().map_or("none".to_owned(), |b| b.split('[').next().unwrap_or(b).to_owned());
    vec![
        format!("§bMode: {}", s.mode.name()),
        format!("§dRange: {}", s.range),
        format!("§2Block: {block}"),
        format!("§aEnergy: {}/{} FE", crate::shrine::grouped(u64::from(s.energy)), crate::shrine::grouped(u64::from(CAPACITY))),
        "§8Sneak + right-click: pick a block. G menu, R range, U undo, H anchor".to_owned(),
    ]
}

/// The bar under the gadget: its energy, green to red, hidden when full.
pub fn bar(stack: &ItemStack) -> Option<(i32, u32)> {
    bar_of(Settings::read(&data_of(stack)).energy, CAPACITY)
}

pub fn bar_of(energy: u32, capacity: u32) -> Option<(i32, u32)> {
    if energy >= capacity {
        return None;
    }
    let f = energy as f32 / capacity as f32;
    let width = ((13.0 * f) as i32).min(13);
    // Mth.hsvToRgb(f / 3, 1, 1): red to green.
    let (r, g, b) = hsv(f / 3.0);
    Some((width, (r << 16) | (g << 8) | b))
}

fn hsv(h: f32) -> (u32, u32, u32) {
    let i = (h * 6.0).floor();
    let f = h * 6.0 - i;
    let (p, q, t) = (0.0, 1.0 - f, f);
    let (r, g, b) = match i as i32 % 6 {
        0 => (1.0, t, p),
        1 => (q, 1.0, p),
        2 => (p, 1.0, t),
        3 => (p, q, 1.0),
        4 => (t, p, 1.0),
        _ => (1.0, p, q),
    };
    ((r * 255.0) as u32, (g * 255.0) as u32, (b * 255.0) as u32)
}

// ---- The server: using it ----

/// Where the gadget is held: the slot to write it back to, and the stack.
fn held(host: &dyn ServerHost, player: u128) -> Option<(u32, ItemStack)> {
    let p = host.player(player)?;
    let main = p.selected_slot(host)? as u32;
    let slots = p.inventory_slots(host)?;
    [main, 40].into_iter().find_map(|slot| {
        slots.iter().find(|(n, s)| *n == slot && s.item().id(host) == GADGET).map(|(n, s)| (*n, s.clone()))
    })
}

fn put_back(host: &mut dyn ServerHost, player: u128, slot: u32, stack: ItemStack) {
    if let Some(p) = host.player(player) {
        let _ = p.set_inventory_slot(host, slot, Some(stack));
    }
}

fn bar_line(host: &mut dyn ServerHost, player: u128, line: String) {
    if let Some(p) = host.player(player) {
        let _ = p.action_bar(host, Text::literal(line));
    }
}

fn who(host: &dyn ServerHost, player: u128) -> Option<Who> {
    let p = host.player(player)?;
    let e = p.entity();
    let pos = e.position(host)?;
    let eye = e.eye_position(host)?;
    let yaw = e.rotation(host)?[0];
    Some(Who { block: pos.map(|v| v.floor() as i32), y: pos[1], eye_y: eye[1], facing: facing(yaw) })
}

/// Whether a block may go at `pos` now: in the world's height, and only air, water or plants there.
fn open_at(host: &dyn Host, level: LevelRef, pos: [i32; 3]) -> bool {
    let Some(state) = level.block_state(host, pos) else { return false };
    host.block_states().replaceable(state).unwrap_or(false)
}

fn block_name_at(host: &dyn Host, level: LevelRef, pos: [i32; 3]) -> Option<String> {
    level.block_state(host, pos).and_then(|s| host.block_state_string(s))
}

/// The places the gadget in `player`'s hand would build where they look.
fn targets(host: &dyn ServerHost, player: u128, s: &Settings) -> Option<(LevelRef, Vec<[i32; 3]>)> {
    let p = host.player(player)?;
    let level = p.level(host)?;
    if !s.anchor.is_empty() {
        let list = s.anchor.iter().copied().filter(|q| open_at(host, level, *q)).collect();
        return Some((level, list));
    }
    let hit = p.entity().pick(host, REACH)?;
    if hit.miss {
        return None;
    }
    let w = who(host, player)?;
    let list = collect(
        s.mode,
        normal(hit.face),
        hit.block,
        &w,
        s.range,
        s.top,
        s.fuzzy,
        &mut |q| open_at(host, level, q),
        &mut |q| block_name_at(host, level, q),
    );
    Some((level, list))
}

/// How many of `item` the player carries.
fn carried(host: &dyn ServerHost, player: u128, item: mod_api::ItemKey) -> u32 {
    let Some(p) = host.player(player) else { return 0 };
    p.inventory_slots(host).unwrap_or_default().iter().filter(|(_, s)| s.item() == item).map(|(_, s)| s.count()).sum()
}

/// Takes one `item` from the player's inventory.
fn take_one(host: &mut dyn ServerHost, player: u128, item: mod_api::ItemKey) -> bool {
    let Some(p) = host.player(player) else { return false };
    let slots = p.inventory_slots(host).unwrap_or_default();
    let Some((slot, stack)) = slots.into_iter().find(|(_, s)| s.item() == item) else { return false };
    p.set_inventory_slot(host, slot, stack.shrink(1)).is_ok()
}

/// A right-click with the gadget: sneaking picks the block looked at, else it builds.
/// The gadget is turned off for now: no recipe, and it does nothing in hand.
pub const ENABLED: bool = false;

pub fn use_gadget(host: &mut dyn ServerHost, player: u128) {
    if !crate::fresh_click(player) {
        return;
    }
    if !ENABLED {
        if let Some(p) = host.player(player) {
            let _ = p.action_bar(host, mod_api::Text::literal("The Building Gadget is turned off"));
        }
        return;
    }
    let Some((slot, stack)) = held(host, player) else { return };
    let Some(p) = host.player(player) else { return };
    let mut data = data_of(&stack);
    let mut s = Settings::read(&data);
    if p.is_secondary_use_active(host) == Some(true) {
        let Some(level) = p.level(host) else { return };
        let Some(hit) = p.entity().pick(host, REACH).filter(|h| !h.miss) else { return };
        let Some(state) = level.block_state(host, hit.block) else { return };
        let name = host.block_state_string(state).unwrap_or_default();
        let unbreakable = host.block_states().destroy_speed(state).is_some_and(|v| v < 0.0);
        let id = name.split('[').next().unwrap_or_default().to_owned();
        let flowing = (id == "minecraft:water" || id == "minecraft:lava") && !name.contains("level=0");
        if is_air(&name) || unbreakable || flowing || name.is_empty() {
            bar_line(host, player, "Invalid Block".to_owned());
            return;
        }
        s.state = Some(name);
        s.write(&mut data);
        put_back(host, player, slot, with_data(stack, data));
        bar_line(host, player, format!("Block: {id}"));
        return;
    }
    let Some(state_name) = s.state.clone() else { return };
    let Some(state) = host.block_state_id(&state_name) else { return };
    let block_id = state_name.split('[').next().unwrap_or_default().to_owned();
    let item = host.block_key(&block_id).and_then(|b| host.block_item(b));
    let Some((level, list)) = targets(host, player, &s) else { return };
    let creative = p.has_infinite_materials(host) == Some(true);
    let mut placed = Vec::new();
    let mut out_of = None;
    // A kappa builds for less, and their heart pays once the gadget is empty.
    let cost = crate::hearts::tool_cost(player, COST);
    for pos in list {
        if !creative && s.energy < cost && !crate::hearts::can_pay(host, player, cost) {
            out_of = Some("Gadget out of power!".to_owned());
            break;
        }
        if !creative {
            let Some(item) = item else {
                out_of = Some(format!("Missing: {block_id}"));
                break;
            };
            if carried(host, player, item) == 0 {
                out_of = Some(format!("Missing: {block_id}"));
                break;
            }
        }
        if !open_at(host, level, pos) || p.place_block(host, level, pos, state, true).is_err() {
            continue;
        }
        if !creative {
            if let Some(item) = item {
                take_one(host, player, item);
            }
            if s.energy >= cost {
                s.energy -= cost;
            } else {
                crate::hearts::pay(host, player, cost);
            }
        }
        placed.push(pos);
    }
    // The stack may have moved while items were taken: read it again.
    let Some((slot, stack)) = held(host, player) else { return };
    let mut data = data_of(&stack);
    let energy = s.energy;
    let mut fresh = Settings::read(&data);
    fresh.energy = if creative { fresh.energy } else { energy };
    fresh.anchor.clear();
    fresh.write(&mut data);
    if !placed.is_empty() {
        let mut list = undo_list(&data);
        list.push(Build { dim: level.dimension_id().to_owned(), state: state_name, places: placed.clone() });
        if list.len() > UNDO_KEEP {
            list.remove(0);
        }
        set_undo_list(&mut data, &list);
        let at = placed[0].map(|v| f64::from(v) + 0.5);
        level.play_sound(host, "minecraft:block.stone.place", at, SoundSource::Blocks, 1.0, 1.0);
    }
    put_back(host, player, slot, with_data(stack, data));
    if let Some(line) = out_of {
        bar_line(host, player, line);
    }
}

/// U: the last build taken back, its blocks given back.
fn undo(host: &mut dyn ServerHost, player: u128) {
    let Some((slot, stack)) = held(host, player) else { return };
    let mut data = data_of(&stack);
    let mut list = undo_list(&data);
    let Some(last) = list.last().cloned() else {
        bar_line(host, player, "Nothing to undo".to_owned());
        return;
    };
    let Some(level) = host.level(&last.dim) else { return };
    if let Some(far) = last.places.iter().find(|q| !crate::is_loaded_at(host, level, **q)) {
        bar_line(host, player, format!("Undo Failed: Chunks are not loaded (Too far away): {}, {}, {}", far[0], far[1], far[2]));
        return;
    }
    let creative = host.player(player).and_then(|p| p.has_infinite_materials(host)) == Some(true);
    let air = host.block_state_id("minecraft:air");
    let block_id = last.state.split('[').next().unwrap_or_default().to_owned();
    let mut back = 0;
    for pos in last.places.iter().rev() {
        let here = block_name_at(host, level, *pos);
        if here.as_deref().and_then(|h| h.split('[').next()) != Some(block_id.as_str()) {
            continue;
        }
        if let Some(air) = air
            && level.set_block(host, *pos, air, mod_api::BlockUpdateFlags::default()).unwrap_or(false)
        {
            back += 1;
        }
    }
    list.pop();
    set_undo_list(&mut data, &list);
    put_back(host, player, slot, with_data(stack, data));
    if !creative {
        for _ in 0..back {
            crate::give(host, player, &block_id);
        }
    }
}

/// H: the anchor set to what would be built now, or cleared.
fn anchor(host: &mut dyn ServerHost, player: u128) {
    let Some((slot, stack)) = held(host, player) else { return };
    let mut data = data_of(&stack);
    let mut s = Settings::read(&data);
    let line = if s.anchor.is_empty() {
        let Some((_, list)) = targets(host, player, &s) else { return };
        let Some(first) = list.first().copied() else { return };
        s.anchor = list;
        format!("Anchor Set to: {}, {}, {}", first[0], first[1], first[2])
    } else {
        s.anchor.clear();
        "Anchor Cleared".to_owned()
    };
    s.write(&mut data);
    put_back(host, player, slot, with_data(stack, data));
    bar_line(host, player, line);
}

fn change(host: &mut dyn ServerHost, player: u128, f: impl FnOnce(&mut Settings)) -> Option<Settings> {
    let (slot, stack) = held(host, player)?;
    let mut data = data_of(&stack);
    let mut s = Settings::read(&data);
    f(&mut s);
    s.write(&mut data);
    put_back(host, player, slot, with_data(stack, data));
    Some(s)
}

// ---- The keys, from the client ----

static KEYS_IN: LazyLock<Mutex<Vec<(u128, u8)>>> = LazyLock::new(Default::default);

/// A key the client sent: done on the next tick.
pub fn receive_key(player: u128, bytes: &[u8]) {
    if !ENABLED {
        return;
    }
    if let (Some(b), Ok(mut q)) = (bytes.first(), KEYS_IN.lock()) {
        q.push((player, *b));
    }
}

/// Each tick: the keys pressed.
pub fn tick(host: &mut dyn ServerHost) {
    let keys: Vec<(u128, u8)> = KEYS_IN.lock().map(|mut q| std::mem::take(&mut *q)).unwrap_or_default();
    for (player, key) in keys {
        match key {
            b'm' => open_menu(host, player),
            b'r' => {
                if let Some(s) = change(host, player, |s| s.range = if s.range >= MAX_RANGE { 1 } else { s.range + 1 }) {
                    bar_line(host, player, format!("Range set to: {}", s.range));
                }
            }
            b'u' => undo(host, player),
            b'a' => anchor(host, player),
            _ => {}
        }
    }
}

// ---- G: the gadget's menu, a chest menu of the old kind ----

const MENU_RANGE_DOWN: usize = 10;
const MENU_RANGE: usize = 11;
const MENU_RANGE_UP: usize = 12;
const MENU_TOP: usize = 14;
const MENU_FUZZY: usize = 15;
const MENU_UNDO: usize = 16;
const MENU_ANCHOR: usize = 17;

static OPEN: LazyLock<Mutex<HashMap<u128, i32>>> = LazyLock::new(Default::default);

fn shown(host: &dyn ServerHost, id: &str, count: u32, name: &str, lore: &[String]) -> Option<ItemStack> {
    let mut stack = crate::stack_of(host, id)?;
    if count > 1 {
        let _ = stack.set_count(count);
    }
    let lore: Vec<Text> = lore.iter().map(|l| Text::literal(l.clone())).collect();
    let _ = stack.set_display(host, Some(&Text::literal(name.to_owned())), &lore);
    Some(stack)
}

fn menu_items(host: &dyn ServerHost, s: &Settings) -> Vec<Option<ItemStack>> {
    let mut out: Vec<Option<ItemStack>> = vec![None; 18];
    for (i, m) in MODES.iter().enumerate() {
        let on = *m == s.mode;
        let name = if on { format!("§a> {}", m.name()) } else { format!("§f{}", m.name()) };
        let lore = if on { vec!["§aSelected".to_owned()] } else { vec!["§7Click to use".to_owned()] };
        out[i] = shown(host, m.icon(), 1, &name, &lore);
    }
    let toggle = |on: bool| if on { "§aon" } else { "§coff" };
    out[MENU_RANGE_DOWN] = shown(host, "minecraft:red_stained_glass_pane", 1, "§cRange -1", &[]);
    out[MENU_RANGE] = shown(host, "minecraft:paper", s.range as u32, &format!("§dRange: {}", s.range), &["§71 to 15".to_owned()]);
    out[MENU_RANGE_UP] = shown(host, "minecraft:lime_stained_glass_pane", 1, "§aRange +1", &[]);
    out[MENU_TOP] = shown(host, "minecraft:lever", 1, &format!("§fPlace on top: {}", toggle(s.top)), &[]);
    out[MENU_FUZZY] = shown(host, "minecraft:cobweb", 1, &format!("§fFuzzy: {}", toggle(s.fuzzy)), &["§7Surface builds on any block, not only the one looked at".to_owned()]);
    out[MENU_UNDO] = shown(host, "minecraft:clock", 1, "§fUndo", &["§7Takes back the last build (U)".to_owned()]);
    let anchored = !s.anchor.is_empty();
    out[MENU_ANCHOR] = shown(host, "minecraft:ender_eye", 1, &format!("§fAnchor: {}", toggle(anchored)), &["§7Keeps what is shown to build later (H)".to_owned()]);
    out
}

fn open_menu(host: &mut dyn ServerHost, player: u128) {
    let Some((_, stack)) = held(host, player) else { return };
    let s = Settings::read(&data_of(&stack));
    let items = menu_items(host, &s);
    if let Ok(Some(window)) = host.open_menu(player, 2, Text::literal("Building Gadget"), items, MenuReplace::CloseFirst)
        && let Ok(mut o) = OPEN.lock()
    {
        o.insert(player, window);
    }
}

/// A click in a menu: ours when its window is the gadget's.
pub fn menu_clicked(host: &mut dyn ServerHost, event: &mod_api::MenuClickedEvent) {
    if !ENABLED {
        return;
    }
    let player = event.uuid;
    if OPEN.lock().ok().and_then(|o| o.get(&player).copied()) != Some(event.window) || event.slot < 0 {
        return;
    }
    let slot = event.slot as usize;
    match slot {
        MENU_UNDO => undo(host, player),
        MENU_ANCHOR => anchor(host, player),
        _ => {
            change(host, player, |s| match slot {
                n if n < MODES.len() => s.mode = MODES[n],
                MENU_RANGE_DOWN => s.range = (s.range - 1).max(1),
                MENU_RANGE_UP => s.range = (s.range + 1).min(MAX_RANGE),
                MENU_TOP => s.top = !s.top,
                MENU_FUZZY => s.fuzzy = !s.fuzzy,
                _ => {}
            });
        }
    }
    if let Some((_, stack)) = held(host, player) {
        let items = menu_items(host, &Settings::read(&data_of(&stack)));
        let _ = host.menu_set_items(player, event.window, items);
    }
}

pub fn menu_closed(event: &mod_api::MenuClosedEvent) {
    if let Ok(mut o) = OPEN.lock()
        && o.get(&event.uuid) == Some(&event.window)
    {
        o.remove(&event.uuid);
    }
}

// ---- The client: keys and the ghost ----

fn client_gadget(host: &dyn mod_api::ClientHost) -> Option<ItemStack> {
    let p = host.local_player()?;
    for hand in [Hand::Main, Hand::Off] {
        if let Some(s) = mod_api::LivingRef::new(p.entity()).hand_item(host, hand)
            && s.item().id(host) == GADGET
        {
            return Some(s);
        }
    }
    None
}

/// Each client tick: the gadget's keys sent while it is held.
pub fn client_tick(host: &mut dyn mod_api::ClientHost) {
    if !ENABLED {
        return;
    }
    let holding = client_gadget(host).is_some();
    for (id, _, _) in KEYS {
        if host.consume_click("kappa_tech", id) && holding {
            let b = id.as_bytes()[7];
            let _ = host.send_payload_to_server(&mod_api::PayloadId(KEY_PAYLOAD.into()), mod_api::PayloadBytes(vec![b]));
        }
    }
}

static GHOST: LazyLock<Mutex<(u64, Vec<[i32; 3]>)>> = LazyLock::new(Default::default);

/// The places the held gadget would build, worked out at most every 100 ms.
fn ghost(host: &dyn mod_api::ClientHost) -> Vec<[i32; 3]> {
    let now = host.millis();
    if let Ok(g) = GHOST.lock()
        && now.saturating_sub(g.0) < 100
    {
        return g.1.clone();
    }
    let list = ghost_now(host).unwrap_or_default();
    if let Ok(mut g) = GHOST.lock() {
        *g = (now, list.clone());
    }
    list
}

fn ghost_now(host: &dyn mod_api::ClientHost) -> Option<Vec<[i32; 3]>> {
    let stack = client_gadget(host)?;
    let s = Settings::read(&data_of(&stack));
    s.state.as_ref()?;
    let p = host.local_player()?;
    let level = p.level(host)?;
    if !s.anchor.is_empty() {
        return Some(s.anchor.clone());
    }
    let e = p.entity();
    let hit = e.pick(host, REACH).filter(|h| !h.miss)?;
    let pos = e.position(host)?;
    let w = Who { block: pos.map(|v| v.floor() as i32), y: pos[1], eye_y: e.eye_position(host)?[1], facing: facing(e.rotation(host)?[0]) };
    Some(collect(
        s.mode,
        normal(hit.face),
        hit.block,
        &w,
        s.range,
        s.top,
        s.fuzzy,
        &mut |q| open_at(host, level, q),
        &mut |q| block_name_at(host, level, q),
    ))
}

/// The ghost: a light Kappa-blue box on each place, outlined.
pub fn draw(host: &dyn mod_api::ClientHost, draw: &mut dyn mod_api::WorldDrawContext) {
    if !ENABLED {
        return;
    }
    let list = ghost(host);
    if list.is_empty() {
        return;
    }
    let fill = 0x3060_C8F0u32;
    let edge = 0xC060_D8FFu32;
    let mut quads = Vec::new();
    let mut lines = Vec::new();
    for p in list.iter().take(1024) {
        let [x, y, z] = p.map(f64::from);
        let (a, b) = (0.02, 0.98);
        let c = |dx: f64, dy: f64, dz: f64| [x + dx, y + dy, z + dz];
        for face in [
            [c(a, a, a), c(b, a, a), c(b, a, b), c(a, a, b)],
            [c(a, b, a), c(a, b, b), c(b, b, b), c(b, b, a)],
            [c(a, a, a), c(a, b, a), c(b, b, a), c(b, a, a)],
            [c(a, a, b), c(b, a, b), c(b, b, b), c(a, b, b)],
            [c(a, a, a), c(a, a, b), c(a, b, b), c(a, b, a)],
            [c(b, a, a), c(b, b, a), c(b, b, b), c(b, a, b)],
        ] {
            quads.push(mod_api::WorldQuad::new(face, fill, mod_api::WorldDepth::Tested));
        }
        let corners = [c(a, a, a), c(b, a, a), c(b, a, b), c(a, a, b), c(a, b, a), c(b, b, a), c(b, b, b), c(a, b, b)];
        for (i, j) in [(0, 1), (1, 2), (2, 3), (3, 0), (4, 5), (5, 6), (6, 7), (7, 4), (0, 4), (1, 5), (2, 6), (3, 7)] {
            lines.push(mod_api::WorldLine::new(corners[i], corners[j], edge, 1.5, mod_api::WorldDepth::Tested));
        }
    }
    let _ = draw.quads(&quads);
    let _ = draw.lines(&lines);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn me() -> Who {
        Who { block: [0, 64, 0], y: 64.0, eye_y: 65.62, facing: [0, 0, 1] }
    }

    fn run(mode: Mode, face: [i32; 3], start: [i32; 3], range: i32) -> Vec<[i32; 3]> {
        collect(mode, face, start, &me(), range, false, false, &mut |_| true, &mut |p| {
            Some(if p[1] <= 63 { "minecraft:stone".to_owned() } else { "minecraft:air".to_owned() })
        })
    }

    #[test]
    fn build_to_me_fills_toward_the_player() {
        // The block 5 north of the player's feet, its south face hit: 4 blocks back to them.
        let got = run(Mode::BuildToMe, [0, 0, 1], [0, 64, -5], 1);
        assert_eq!(got, vec![[0, 64, -4], [0, 64, -3], [0, 64, -2], [0, 64, -1]]);
    }

    #[test]
    fn rows_columns_and_walls_have_their_sizes() {
        assert_eq!(run(Mode::HorizontalRow, [0, 1, 0], [3, 63, 3], 5).len(), 5);
        assert_eq!(run(Mode::VerticalColumn, [0, 1, 0], [3, 63, 3], 5), (1..=5).map(|i| [3, 63 + i, 3]).collect::<Vec<_>>());
        assert_eq!(run(Mode::VerticalColumn, [1, 0, 0], [3, 70, 3], 5).len(), 5);
        assert_eq!(run(Mode::VerticalWall, [0, 0, 1], [0, 70, 0], 5).len(), 25);
        assert_eq!(run(Mode::HorizontalWall, [0, 1, 0], [0, 63, 0], 5).len(), 25);
        assert_eq!(run(Mode::HorizontalWall, [1, 0, 0], [0, 70, 0], 3).len(), 9);
    }

    #[test]
    fn surface_follows_the_ground_looked_at() {
        // On the stone floor at y 63: the layer above it, 5 by 5.
        let got = run(Mode::Surface, [0, 1, 0], [0, 63, 0], 5);
        assert_eq!(got.len(), 25);
        assert!(got.iter().all(|p| p[1] == 64));
    }

    #[test]
    fn grid_and_stairs_place_something() {
        assert!(!run(Mode::Grid, [0, 1, 0], [0, 63, 0], 4).is_empty());
        assert_eq!(run(Mode::Stairs, [0, 1, 0], [0, 63, 5], 4).len(), 4);
    }

    #[test]
    fn facing_matches_the_game() {
        assert_eq!(facing(0.0), [0, 0, 1]);
        assert_eq!(facing(90.0), [-1, 0, 0]);
        assert_eq!(facing(180.0), [0, 0, -1]);
        assert_eq!(facing(-90.0), [1, 0, 0]);
    }

    #[test]
    fn the_gadget_keeps_its_settings() {
        let s = Settings {
            energy: 1234,
            state: Some("minecraft:oak_stairs[facing=east]".into()),
            mode: Mode::Surface,
            range: 7,
            top: true,
            fuzzy: true,
            anchor: vec![[1, 2, 3], [-4, 5, -6]],
        };
        let mut data = Compound::new();
        s.write(&mut data);
        assert_eq!(Settings::read(&data), s);
        let list = vec![Build { dim: "minecraft:overworld".into(), state: "minecraft:stone".into(), places: vec![[0, 1, 2]] }];
        set_undo_list(&mut data, &list);
        assert_eq!(undo_list(&data), list);
        assert_eq!(Settings::read(&Compound::new()), Settings::default());
    }

    #[test]
    fn the_keys_send_their_letter() {
        let letters: Vec<u8> = KEYS.iter().map(|(id, _, _)| id.as_bytes()[7]).collect();
        assert_eq!(letters, b"mrua");
    }
}
