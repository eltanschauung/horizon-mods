//! Kappa pipes, after Pipez: they join to one another and to any block they can use beside them.
//!
//! As in Pipez, each end of a pipe has its own mode, kept with the pipe and not with the block it
//! touches. Right-click the end with the Kappa Wrench and it goes on to the next:
//!
//! - Giving, as it is set down: what the network carries goes into the block. A plain arm.
//! - Pulling: the pipe takes from the block. The arm has Pipez's wide plate, and puffs sparks or
//!   swirls while something moves, or smoke while it waits for something to pull.
//! - Disconnected: no arm, and nothing goes in or out there.
//!
//! The wrench on a joint between two pipes parts them, or joins them again.
//!
//! - The energy pipe's pulling end moves up to 6,400 FE a tick (a Kappa Cell's rate), through the
//!   game's energy: Kappa Cells and other mods' energy blocks, and the Kappa machines.
//! - The item pipe's moves up to 8 items each half second into other containers, and into the Kappa
//!   Extractor and Boiler what they take. A Kappa Extractor with an item pipe joined to it sends
//!   what it makes down the pipe instead of dropping it.
//! - Gas pipes and network cables have no way to carry: their ends are joined or disconnected.
//! - Pipe upgrades, after Pipez's, go on a pulling end and speed it. A better one swaps in and
//!   gives the old back; an end that stops pulling gives it back too.
//!
//! The ends not simply giving, and their upgrades, are kept in `<world>/kappa_tech/pipes.tsv`.

use std::collections::{HashMap, HashSet, VecDeque};
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{LazyLock, Mutex, OnceLock};

use mod_api::{
    Capability, Direction, ENERGY, EnergyHandler, HostTransaction, ITEMS, ItemResource, ItemStack, LevelRef,
    ServerHost, move_energy, move_resources,
};

use crate::machines::{BOILER, ENERGY_PIPE, TURBINE, FURNACE_HEAT, GAS_PIPE, ITEM_PIPE, Kind, WRENCH};

/// What one energy pipe network moves from one block in a tick, with no upgrade.
pub const ENERGY_RATE: u32 = 6_400;
/// What one item pipe network moves from one container each time it moves, with no upgrade.
pub const ITEM_RATE: u32 = 8;
/// How often item pipes move, in ticks, with no upgrade.
pub const ITEM_EVERY: u64 = 10;

/// A pipe upgrade, after Pipez's, on a block the pipes pull from.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Upgrade {
    Basic,
    Improved,
    Advanced,
    Ultimate,
    /// Creative only, as in Pipez.
    Infinity,
}

impl Upgrade {
    pub const ALL: [Self; 5] = [Self::Basic, Self::Improved, Self::Advanced, Self::Ultimate, Self::Infinity];

    pub fn item(self) -> &'static str {
        match self {
            Self::Basic => "kappa_tech:basic_pipe_upgrade",
            Self::Improved => "kappa_tech:improved_pipe_upgrade",
            Self::Advanced => "kappa_tech:advanced_pipe_upgrade",
            Self::Ultimate => "kappa_tech:ultimate_pipe_upgrade",
            Self::Infinity => "kappa_tech:infinity_pipe_upgrade",
        }
    }

    pub fn of_item(item: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|u| u.item() == item)
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Basic => "Basic",
            Self::Improved => "Improved",
            Self::Advanced => "Advanced",
            Self::Ultimate => "Ultimate",
            Self::Infinity => "Infinity",
        }
    }

    fn code(self) -> &'static str {
        match self {
            Self::Basic => "1",
            Self::Improved => "2",
            Self::Advanced => "3",
            Self::Ultimate => "4",
            Self::Infinity => "5",
        }
    }

    fn from_code(code: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|u| u.code() == code)
    }
}

/// What an energy pipe network moves from a block in a tick, by the block's upgrade: Pipez's
/// steps, from the Kappa pipes' 6,400 FE.
pub fn energy_rate(upgrade: Option<Upgrade>) -> u32 {
    match upgrade {
        None => ENERGY_RATE,
        Some(Upgrade::Basic) => 16_384,
        Some(Upgrade::Improved) => 32_768,
        Some(Upgrade::Advanced) => 65_536,
        Some(Upgrade::Ultimate) => 131_072,
        Some(Upgrade::Infinity) => u32::MAX,
    }
}

/// The items an item pipe network moves from a container, and every how many ticks, by its
/// upgrade: Pipez's steps (its ultimate moves 64 a tick), from the Kappa pipes' 8 a half second.
pub fn item_rate(upgrade: Option<Upgrade>) -> (u32, u64) {
    match upgrade {
        None => (ITEM_RATE, ITEM_EVERY),
        Some(Upgrade::Basic) => (16, 10),
        Some(Upgrade::Improved) => (16, 5),
        Some(Upgrade::Advanced) => (32, 5),
        Some(Upgrade::Ultimate) => (64, 1),
        Some(Upgrade::Infinity) => (4_096, 1),
    }
}

/// What a wrench or a look says of an upgrade's speed.
pub fn upgrade_line(upgrade: Option<Upgrade>) -> String {
    let (items, every) = item_rate(upgrade);
    let fe = match energy_rate(upgrade) {
        u32::MAX => "all the".to_owned(),
        n => crate::machines::fe(n),
    };
    let per = if every == 1 { "a tick".to_owned() } else { format!("every {every} ticks") };
    format!("{fe} FE a tick, {items} items {per}")
}
/// The most pipes one network reaches.
pub const MAX_PIPES: usize = 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Pipe {
    Energy,
    Item,
    Gas,
    /// The Kappa Terminal's network cable: it carries nothing, it joins containers to a terminal.
    Cable,
    /// The white pipe: power, items and liquids from a Universal Controller's racks (`faces`).
    Universal,
}

impl Pipe {
    pub fn of_block(block: &str) -> Option<Self> {
        match block {
            ENERGY_PIPE => Some(Self::Energy),
            ITEM_PIPE => Some(Self::Item),
            GAS_PIPE => Some(Self::Gas),
            crate::terminal::CABLE => Some(Self::Cable),
            crate::faces::UNIVERSAL => Some(Self::Universal),
            _ => None,
        }
    }

    pub fn block(self) -> &'static str {
        match self {
            Self::Energy => ENERGY_PIPE,
            Self::Item => ITEM_PIPE,
            Self::Gas => GAS_PIPE,
            Self::Cable => crate::terminal::CABLE,
            Self::Universal => crate::faces::UNIVERSAL,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Energy => "Energy pipes",
            Self::Item => "Item pipes",
            Self::Gas => "Gas pipes",
            Self::Cable => "Network cables",
            Self::Universal => "Universal pipes",
        }
    }

    fn code(self) -> &'static str {
        match self {
            Self::Energy => "E",
            Self::Item => "I",
            Self::Gas => "G",
            Self::Cable => "C",
            Self::Universal => "U",
        }
    }

    fn from_code(code: &str) -> Option<Self> {
        match code {
            "E" => Some(Self::Energy),
            "I" => Some(Self::Item),
            "G" => Some(Self::Gas),
            "C" => Some(Self::Cable),
            "U" => Some(Self::Universal),
            _ => None,
        }
    }
}

/// The six neighbours, and the side of this block each is on.
pub const SIDES: [([i32; 3], Direction); 6] = [
    ([0, -1, 0], Direction::Down),
    ([0, 1, 0], Direction::Up),
    ([0, 0, -1], Direction::North),
    ([0, 0, 1], Direction::South),
    ([-1, 0, 0], Direction::West),
    ([1, 0, 0], Direction::East),
];

pub fn opposite(d: Direction) -> Direction {
    match d {
        Direction::Down => Direction::Up,
        Direction::Up => Direction::Down,
        Direction::North => Direction::South,
        Direction::South => Direction::North,
        Direction::West => Direction::East,
        Direction::East => Direction::West,
    }
}

fn add(a: [i32; 3], b: [i32; 3]) -> [i32; 3] {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

// ---- The pipes' ends ----

/// What a pipe's end does with the block it touches.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum End {
    #[default]
    Giving,
    Pulling,
    Disconnected,
}

impl End {
    /// The wrench's turn. Gas pipes and cables carry no way, so theirs only part and join.
    pub fn next(self, pipe: Pipe) -> Self {
        match self {
            Self::Giving if matches!(pipe, Pipe::Energy | Pipe::Item) => Self::Pulling,
            Self::Giving | Self::Pulling => Self::Disconnected,
            Self::Disconnected => Self::Giving,
        }
    }

    /// Its side's value in the pipe's block state.
    pub fn arm(self) -> &'static str {
        match self {
            Self::Giving => "true",
            Self::Pulling => "pulling",
            Self::Disconnected => "false",
        }
    }

    fn code(self) -> &'static str {
        match self {
            Self::Giving => "g",
            Self::Pulling => "p",
            Self::Disconnected => "x",
        }
    }

    fn from_code(code: &str) -> Option<Self> {
        [Self::Giving, Self::Pulling, Self::Disconnected].into_iter().find(|e| e.code() == code)
    }
}

/// One end: its pipe's kind, dimension and place, and which of [`SIDES`] it is on.
pub type At = (Pipe, String, [i32; 3], usize);

/// A setting from before ends had their own: for every pipe of a kind beside a block.
#[derive(Clone, Debug, PartialEq)]
pub struct Old {
    pub pipe: Pipe,
    pub dimension: String,
    pub block: [i32; 3],
    pub end: End,
    pub upgrade: Option<Upgrade>,
}

#[derive(Debug, Default, PartialEq)]
pub struct Marks {
    /// The ends not simply giving; only a pulling one has an upgrade.
    pub ends: HashMap<At, (End, Option<Upgrade>)>,
    /// Settings by block, from an older save, not yet given to the pipes there.
    pub old: Vec<Old>,
}

impl Marks {
    pub fn end(&self, at: &At) -> End {
        self.ends.get(at).map_or(End::Giving, |(e, _)| *e)
    }

    /// Sets an end: the upgrade it gives back, when it stops pulling.
    pub fn set(&mut self, at: At, end: End) -> Option<Upgrade> {
        let upgrade = self.ends.remove(&at).and_then(|(_, u)| u);
        match end {
            End::Giving => upgrade,
            End::Pulling => {
                self.ends.insert(at, (end, upgrade));
                None
            }
            End::Disconnected => {
                self.ends.insert(at, (end, None));
                upgrade
            }
        }
    }

    /// The ends of `pipe` in `dimension` that are `end`: their pipe's place and side.
    pub fn which(&self, pipe: Pipe, dimension: &str, end: End) -> HashSet<([i32; 3], usize)> {
        self.ends.iter().filter(|((p, d, _, _), (e, _))| *p == pipe && d == dimension && *e == end).map(|((_, _, q, i), _)| (*q, *i)).collect()
    }

    /// Every pulling end of `pipe`, in an order that holds.
    pub fn pulling(&self, pipe: Pipe) -> Vec<(String, [i32; 3], usize, Option<Upgrade>)> {
        let mut out: Vec<_> = self
            .ends
            .iter()
            .filter(|((p, _, _, _), (e, _))| *p == pipe && *e == End::Pulling)
            .map(|((_, d, q, i), (_, u))| (d.clone(), *q, *i, *u))
            .collect();
        out.sort_unstable();
        out
    }

    /// An end a line, tab-separated: `end pipe dimension x y z side mode upgrade`; then the older
    /// lines not given to pipes yet, as `old`.
    pub fn encode(&self) -> String {
        let up = |u: &Option<Upgrade>| u.map_or("0", Upgrade::code);
        let mut lines: Vec<String> = self
            .ends
            .iter()
            .map(|((p, d, q, i), (e, u))| format!("end\t{}\t{d}\t{}\t{}\t{}\t{i}\t{}\t{}\n", p.code(), q[0], q[1], q[2], e.code(), up(u)))
            .collect();
        lines.sort_unstable();
        lines.extend(self.old.iter().map(|o| {
            let q = o.block;
            format!("old\t{}\t{}\t{}\t{}\t{}\t{}\t{}\n", o.pipe.code(), o.dimension, q[0], q[1], q[2], o.end.code(), up(&o.upgrade))
        }));
        lines.concat()
    }

    pub fn decode(text: &str) -> Self {
        let mut out = Self::default();
        let mut upgrades: Vec<(String, [i32; 3], Upgrade)> = Vec::new();
        for line in text.lines() {
            let f: Vec<&str> = line.split('\t').collect();
            let pos = |x: &str, y: &str, z: &str| Some([x.parse().ok()?, y.parse().ok()?, z.parse().ok()?]);
            let mut old = |p: &str, d: &str, q: Option<[i32; 3]>, end: Option<End>, upgrade: Option<Upgrade>| {
                if let (Some(pipe), Some(block), Some(end)) = (Pipe::from_code(p), q, end) {
                    out.old.push(Old { pipe, dimension: d.to_owned(), block, end, upgrade });
                }
            };
            match f.as_slice() {
                ["end", p, d, x, y, z, i, e, u] => {
                    if let (Some(pipe), Some(q), Ok(i @ 0..=5), Some(e)) = (Pipe::from_code(p), pos(x, y, z), i.parse::<usize>(), End::from_code(e)) {
                        out.ends.insert((pipe, (*d).to_owned(), q, i), (e, Upgrade::from_code(u)));
                    }
                }
                ["old", p, d, x, y, z, e, u] => old(p, d, pos(x, y, z), End::from_code(e), Upgrade::from_code(u)),
                // Before 0.8.0: the blocks pulled from, those cut off, and the blocks' upgrades.
                [p, d, x, y, z] => old(p, d, pos(x, y, z), Some(End::Pulling), None),
                ["X", p, d, x, y, z] => old(p, d, pos(x, y, z), Some(End::Disconnected), None),
                ["U", d, x, y, z, u] => {
                    if let (Some(q), Some(u)) = (pos(x, y, z), Upgrade::from_code(u)) {
                        upgrades.push(((*d).to_owned(), q, u));
                    }
                }
                _ => {}
            }
        }
        // A block's one upgrade goes with the first kind of pipe that pulls there.
        for (d, q, u) in upgrades {
            if let Some(o) = out.old.iter_mut().find(|o| o.dimension == d && o.block == q && o.end == End::Pulling) {
                o.upgrade = Some(u);
            }
        }
        out
    }
}

static MARKS: LazyLock<Mutex<Option<(PathBuf, Marks)>>> = LazyLock::new(Default::default);

/// Runs `f` on the open world's marks, loading them first; saved when `f` says so.
fn with_marks<R>(host: &dyn ServerHost, f: impl FnOnce(&mut Marks) -> (R, bool)) -> Option<R> {
    let path = host.world_dir()?.join(crate::machines::NS).join("pipes.tsv");
    let mut guard = MARKS.lock().ok()?;
    if guard.as_ref().is_none_or(|(p, _)| *p != path) {
        let text = std::fs::read_to_string(&path).unwrap_or_default();
        *guard = Some((path.clone(), Marks::decode(&text)));
    }
    let (_, marks) = guard.as_mut()?;
    let (result, save) = f(marks);
    if save {
        crate::write(&path, &marks.encode());
    }
    Some(result)
}

// ---- Networks ----

/// The blocks a network of `pipe` touches, from the pipes `starts`: each block (not a pipe of
/// it, not air) and the side of it a pipe touches, nearest first.
/// A network's ends, kept for a second: the energy and item pipes ask every tick, and walking
/// every pipe again each time was most of the mod's server load. A pipe placed or broken shows
/// within the second.
type NetKey = (&'static str, String, Vec<[i32; 3]>);
static NETWORKS: LazyLock<Mutex<(u64, HashMap<NetKey, Vec<([i32; 3], Direction)>>)>> = LazyLock::new(Default::default);

pub fn network(host: &dyn ServerHost, level: LevelRef, pipe: Pipe, starts: &[[i32; 3]]) -> Vec<([i32; 3], Direction)> {
    let second = crate::ticks() / 20;
    let mut sorted = starts.to_vec();
    sorted.sort_unstable();
    let key: NetKey = (pipe.block(), level.dimension_id().to_owned(), sorted);
    if let Ok(mut cache) = NETWORKS.lock() {
        if cache.0 != second {
            *cache = (second, HashMap::new());
        }
        if let Some(ends) = cache.1.get(&key) {
            return ends.clone();
        }
    }
    let ends = network_now(host, level, pipe, starts);
    if let Ok(mut cache) = NETWORKS.lock()
        && cache.0 == second
        && cache.1.len() < 4096
    {
        cache.1.insert(key, ends.clone());
    }
    ends
}

/// A network's ends, walked now: none of them disconnected.
pub fn network_now(host: &dyn ServerHost, level: LevelRef, pipe: Pipe, starts: &[[i32; 3]]) -> Vec<([i32; 3], Direction)> {
    let mut seen: HashSet<[i32; 3]> = starts.iter().copied().collect();
    let mut queue: VecDeque<[i32; 3]> = starts.iter().copied().collect();
    let mut ends = Vec::new();
    let cut = which(host, level, pipe, End::Disconnected);
    while let Some(p) = queue.pop_front() {
        for (i, (d, dir)) in SIDES.into_iter().enumerate() {
            let q = add(p, d);
            if cut.contains(&(p, i)) || seen.contains(&q) || !crate::is_loaded_at(host, level, q) {
                continue;
            }
            let Some(block) = crate::block_at(host, level, q) else { continue };
            if block == pipe.block() {
                if seen.len() < MAX_PIPES && !cut.contains(&(q, across(i))) {
                    seen.insert(q);
                    queue.push_back(q);
                }
            } else if !is_air(&block) && Pipe::of_block(&block).is_none() && crate::faces::lets_join(host, level.dimension_id(), q, across(i), pipe) {
                ends.push((q, opposite(dir)));
            }
        }
    }
    ends
}

/// The side facing side `i` of [`SIDES`].
pub fn across(i: usize) -> usize {
    i ^ 1
}

fn which(host: &dyn ServerHost, level: LevelRef, pipe: Pipe, end: End) -> HashSet<([i32; 3], usize)> {
    let mut found = with_marks(host, |m| (m.which(pipe, level.dimension_id(), end), false)).unwrap_or_default();
    if end == End::Pulling {
        found.extend(crate::faces::emptying(host, pipe).into_iter().filter(|(d, _, _)| d == level.dimension_id()).map(|(_, q, i)| (q, i)));
    }
    found
}

/// Every pulling end of `pipe`: those the wrench set, and those at an Auto-empty face.
fn pulling_ends(host: &dyn ServerHost, pipe: Pipe) -> Vec<(String, [i32; 3], usize, Option<Upgrade>)> {
    let mut out = with_marks(host, |m| (m.pulling(pipe), false)).unwrap_or_default();
    for (d, q, i) in crate::faces::emptying(host, pipe) {
        if !out.iter().any(|e| e.0 == d && e.1 == q && e.2 == i) {
            out.push((d, q, i, None));
        }
    }
    out
}

/// The pipe's end that touches the block at `q` on its side `side`.
fn end_of(q: [i32; 3], side: Direction) -> ([i32; 3], usize) {
    let i = SIDES.iter().position(|(_, d)| *d == side).unwrap_or(0);
    (add(q, SIDES[i].0), across(i))
}

/// The walked networks forgotten, so a change shows at once.
fn look_again() {
    if let Ok(mut cache) = NETWORKS.lock() {
        cache.1.clear();
    }
}

fn is_air(block: &str) -> bool {
    matches!(block, "minecraft:air" | "minecraft:cave_air" | "minecraft:void_air")
}

/// The pipes of `pipe` joined to the block at `pos`, and the side of `pos` each is on.
pub fn pipes_beside(host: &dyn ServerHost, level: LevelRef, pipe: Pipe, pos: [i32; 3]) -> Vec<([i32; 3], Direction)> {
    let beside: Vec<_> = SIDES
        .iter()
        .map(|&(d, dir)| (add(pos, d), dir))
        .filter(|&(q, _)| crate::block_at(host, level, q).as_deref() == Some(pipe.block()))
        .collect();
    if beside.is_empty() {
        return beside;
    }
    let cut = which(host, level, pipe, End::Disconnected);
    beside.into_iter().filter(|&(_, side)| !cut.contains(&end_of(pos, side))).collect()
}

// ---- What pipe ends show ----

/// The particles pipe ends show: sparks for power moving, swirls for items, smoke while waiting.
pub static PARTICLES: OnceLock<[mod_api::ParticleKey; 3]> = OnceLock::new();

fn direction_name(d: Direction) -> &'static str {
    match d {
        Direction::Down => "down",
        Direction::Up => "up",
        Direction::North => "north",
        Direction::South => "south",
        Direction::West => "west",
        Direction::East => "east",
    }
}

fn offset(d: Direction) -> [i32; 3] {
    SIDES.iter().find(|(_, s)| *s == d).map_or([0, 0, 0], |(o, _)| *o)
}

/// Puffs at the face of the block at `pos` a pipe touches on `side`: `0` sparks, `1` swirls,
/// `2` smoke.
fn show_end(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], side: Direction, which: usize) {
    let Some(keys) = PARTICLES.get() else { return };
    let o = offset(side);
    let at = [0, 1, 2].map(|i| f64::from(pos[i]) + 0.5 + 0.55 * f64::from(o[i]));
    let options = mod_api::ParticleOptions::simple(keys[which]);
    let (count, speed) = if which == 2 { (1, 0.0) } else { (4, 0.05) };
    let _ = level.send_particles(host, &options, None, at, [0.15, 0.15, 0.15], speed, count);
}

/// The pipes whose arms are to be looked at again: set down, or with a neighbour changed. Their
/// level isn't given there, so it is looked for.
static LOOK: LazyLock<Mutex<HashSet<[i32; 3]>>> = LazyLock::new(Default::default);

/// The pipes beside `pos` are to look again (a block set down without telling its neighbours).
pub fn look_beside(pos: [i32; 3]) {
    if let Ok(mut l) = LOOK.lock() {
        l.extend(SIDES.iter().map(|(d, _)| add(pos, *d)));
    }
}

/// Pipes looked at in one tick, so a huge paste spreads over a few.
const LOOKS: usize = 512;

pub struct PipePart;

#[mod_api::horizon_part]
impl mod_api::BlockPart for PipePart {
    fn update_shape(&self, _: &mut dyn mod_api::LevelTicksHost, event: &mut mod_api::UpdateShapeEvent) -> Option<mod_api::BlockState> {
        if let Ok(mut l) = LOOK.lock() {
            l.insert([event.pos.x, event.pos.y, event.pos.z]);
        }
        Some(event.state)
    }

    fn state_for_placement(
        &self,
        _: &dyn mod_api::LevelHost,
        event: &mut mod_api::StateForPlacementEvent<'_>,
    ) -> Option<Option<mod_api::BlockState>> {
        let p = event.context.pos;
        if let Ok(mut l) = LOOK.lock() {
            l.insert([p.x, p.y, p.z]);
        }
        None
    }
}

/// Whether `pipe` has a use for the block at `q`, reached from its side `side`.
fn joins(host: &mut dyn ServerHost, level: LevelRef, pipe: Pipe, q: [i32; 3], side: Direction, block: &str) -> bool {
    if is_air(block) || Pipe::of_block(block).is_some() {
        return false;
    }
    let face = SIDES.iter().position(|(_, d)| *d == side).unwrap_or(0);
    if !crate::faces::lets_join(host, level.dimension_id(), q, face, pipe) {
        return false;
    }
    if block == crate::faces::CONTROLLER {
        let port = crate::faces::is_port(host, level, q, side);
        return match pipe {
            Pipe::Cable | Pipe::Energy => port,
            Pipe::Universal => !port,
            _ => false,
        };
    }
    if crate::faces::is_rack(block) && matches!(pipe, Pipe::Cable | Pipe::Energy) {
        return true;
    }
    let items = |host: &mut dyn ServerHost| level.capability(host, &ITEMS, q, Some(side)).is_some_and(|c| c.size(host) > 0);
    match pipe {
        Pipe::Energy => energy_end(host, level, q, side, block).is_some(),
        Pipe::Item => matches!(Kind::of_block(block), Some(Kind::Extractor | Kind::Boiler)) || (Kind::of_block(block).is_none() && items(host)),
        Pipe::Gas => block == BOILER || block == TURBINE || FURNACES.contains(&block),
        Pipe::Cable => block == crate::terminal::TERMINAL || items(host),
        Pipe::Universal => {
            !crate::faces::is_rack(block)
                && (items(host)
                    || energy_end(host, level, q, side, block).is_some()
                    || level.capability(host, &mod_api::FLUIDS, q, Some(side)).is_some())
        }
    }
}

/// The arms of the pipe at `pos` made to show its ends.
fn settle(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3]) {
    let Some(pipe) = crate::block_at(host, level, pos).and_then(|b| Pipe::of_block(&b)) else { return };
    let dimension = level.dimension_id().to_owned();
    let Some(before) = level.block_state(host, pos).and_then(|s| host.block_state_string(s)) else { return };
    let mut now = before.clone();
    for (i, (d, dir)) in SIDES.into_iter().enumerate() {
        let q = add(pos, d);
        if !crate::is_loaded_at(host, level, q) {
            continue;
        }
        let block = crate::block_at(host, level, q).unwrap_or_default();
        if block == crate::faces::CONTROLLER {
            crate::faces::note_controller(host, q);
        }
        let (end, other) = with_marks(host, |m| {
            let of = |p, i| m.end(&(pipe, dimension.clone(), p, i));
            ((of(pos, i), of(q, across(i))), false)
        })
        .unwrap_or_default();
        let arm = if block == pipe.block() {
            if end == End::Disconnected || other == End::Disconnected { "false" } else { "true" }
        } else if end != End::Disconnected && joins(host, level, pipe, q, opposite(dir), &block) {
            end.arm()
        } else {
            "false"
        };
        if let Some(next) = crate::server::with_property(&now, direction_name(dir), arm) {
            now = next;
        }
    }
    if now != before
        && let Some(state) = host.block_state_id(&now)
    {
        let _ = level.set_block(host, pos, state, mod_api::BlockUpdateFlags::CLIENTS | mod_api::BlockUpdateFlags::KNOWN_SHAPE);
    }
}

/// Each tick: the arms of the pipes set down or changed beside.
pub fn arms_tick(host: &mut dyn ServerHost) {
    let look: Vec<[i32; 3]> = {
        let Ok(mut l) = LOOK.lock() else { return };
        if l.is_empty() {
            return;
        }
        let some: Vec<_> = l.iter().copied().take(LOOKS).collect();
        some.iter().for_each(|p| {
            l.remove(p);
        });
        some
    };
    look_again();
    for level in crate::levels_played(host) {
        for &pos in &look {
            if crate::is_loaded_at(host, level, pos) {
                settle(host, level, pos);
            }
        }
    }
}

/// Each second: an older save's settings given to the pipes there, and the ends of pipes that are
/// gone forgotten, their upgrades dropped.
pub fn sweep(host: &mut dyn ServerHost) {
    let old = with_marks(host, |m| (m.old.clone(), false)).unwrap_or_default();
    for o in old {
        let Some(level) = host.level(&o.dimension) else { continue };
        if !crate::is_loaded_at(host, level, o.block) || SIDES.iter().any(|(d, _)| !crate::is_loaded_at(host, level, add(o.block, *d))) {
            continue;
        }
        let beside = pipes_beside(host, level, o.pipe, o.block);
        let left = with_marks(host, |m| {
            m.old.retain(|x| *x != o);
            let mut upgrade = o.upgrade;
            for &(_, side) in &beside {
                let (p, i) = end_of(o.block, side);
                let at = (o.pipe, o.dimension.clone(), p, i);
                m.set(at.clone(), o.end);
                if o.end == End::Pulling
                    && let Some(e) = m.ends.get_mut(&at)
                {
                    e.1 = upgrade.take();
                }
            }
            (upgrade, true)
        })
        .flatten();
        if let Some(stack) = left.and_then(|u| crate::stack_of(host, u.item())) {
            crate::drop_stack(host, level, o.block, stack);
        }
        look_again();
        for (q, _) in beside {
            settle(host, level, q);
        }
    }
    let ends: HashSet<(Pipe, String, [i32; 3])> =
        with_marks(host, |m| (m.ends.keys().map(|(p, d, q, _)| (*p, d.clone(), *q)).collect(), false)).unwrap_or_default();
    for (pipe, dimension, pos) in ends {
        let Some(level) = host.level(&dimension) else { continue };
        if !crate::is_loaded_at(host, level, pos) || crate::block_at(host, level, pos).is_none_or(|b| b == pipe.block()) {
            continue;
        }
        let upgrades: Vec<Upgrade> = with_marks(host, |m| {
            ((0..6).filter_map(|i| m.ends.remove(&(pipe, dimension.clone(), pos, i))?.1).collect(), true)
        })
        .unwrap_or_default();
        for u in upgrades {
            if let Some(stack) = crate::stack_of(host, u.item()) {
                crate::drop_stack(host, level, pos, stack);
            }
        }
    }
}

/// `items` turned to start at the `n`th, so each block gets its turn first.
fn turn<T>(mut items: Vec<T>, n: usize) -> Vec<T> {
    if !items.is_empty() {
        let k = n % items.len();
        items.rotate_left(k);
    }
    items
}

static TURN: AtomicUsize = AtomicUsize::new(0);

// ---- Energy ----

/// One end of an energy move: a block's energy as the game reaches it, or a Kappa machine's.
enum EnergyEnd {
    Game(Capability<dyn EnergyHandler>),
    Machine,
}

fn energy_end(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], side: Direction, block: &str) -> Option<EnergyEnd> {
    match Kind::of_block(block) {
        Some(Kind::Boiler | Kind::Charger | Kind::Turbine | Kind::Solar | Kind::Wind) => Some(EnergyEnd::Machine),
        Some(_) => None,
        None => level.capability(host, &ENERGY, pos, Some(side)).map(EnergyEnd::Game),
    }
}

/// Whether the block at `pos` holds energy reached from `side` (for the Faith Shrine's links).
pub fn energy_end_at(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], side: Direction, block: &str) -> Option<()> {
    energy_end(host, level, pos, side, block).map(|_| ())
}

/// Whether a block is one of Kappa's generators (a linked one starts as Extract).
pub fn is_generator(block: &str) -> bool {
    matches!(Kind::of_block(block), Some(Kind::Boiler | Kind::Turbine | Kind::Solar | Kind::Wind))
}

/// Moves up to `max` FE between two energy blocks of one level, each reached from its side.
pub fn move_at(
    host: &mut dyn ServerHost,
    level: LevelRef,
    dimension: &str,
    (fpos, fside): ([i32; 3], Direction),
    (tpos, tside): ([i32; 3], Direction),
    max: u32,
) -> u32 {
    let Some(fblock) = crate::block_at(host, level, fpos) else { return 0 };
    let Some(tblock) = crate::block_at(host, level, tpos) else { return 0 };
    let Some(from) = energy_end(host, level, fpos, fside, &fblock) else { return 0 };
    let Some(to) = energy_end(host, level, tpos, tside, &tblock) else { return 0 };
    move_between(host, dimension, (&from, fpos), (&to, tpos), max)
}

/// Moves up to `max` from `from` (at `fpos`) to `to` (at `tpos`): how much moved. A Kappa machine
/// gives only what a boiler has made, and takes into a charger or a boiler (to heat with).
fn move_between(
    host: &mut dyn ServerHost,
    dimension: &str,
    (from, fpos): (&EnergyEnd, [i32; 3]),
    (to, tpos): (&EnergyEnd, [i32; 3]),
    max: u32,
) -> u32 {
    let machine = |host: &mut dyn ServerHost, pos: [i32; 3], f: &mut dyn FnMut(&mut crate::machines::Machine) -> u32| {
        crate::with_store(host, |s| match s.find(dimension, pos) {
            Some(i) => (f(&mut s.machines[i]), false),
            None => (0, false),
        })
        .unwrap_or(0)
    };
    match (from, to) {
        (EnergyEnd::Game(a), EnergyEnd::Game(b)) => host.transaction(|host, tx| move_energy(host, a, b, max, tx)).unwrap_or(0),
        (EnergyEnd::Machine, EnergyEnd::Game(b)) => {
            let have = machine(host, fpos, &mut |m| m.spare().min(max));
            if have == 0 {
                return 0;
            }
            let went = host.transaction(|host, tx| Ok::<_, ()>(b.insert(host, tx, have).min(have))).unwrap_or(0);
            machine(host, fpos, &mut |m| m.give(went));
            went
        }
        (EnergyEnd::Game(a), EnergyEnd::Machine) => {
            let room = machine(host, tpos, &mut |m| m.room().min(max));
            if room == 0 {
                return 0;
            }
            let came = host.transaction(|host, tx| Ok::<_, ()>(a.extract(host, tx, room).min(room))).unwrap_or(0);
            machine(host, tpos, &mut |m| m.take(came));
            came
        }
        (EnergyEnd::Machine, EnergyEnd::Machine) => {
            let room = machine(host, tpos, &mut |m| m.room().min(max));
            let went = machine(host, fpos, &mut |m| m.give(room));
            machine(host, tpos, &mut |m| m.take(went));
            went
        }
    }
}

/// Where a network's power or items go from the pulling end (`pipe`, side `i`) at `from`: its ends
/// that give, but to the block pulled from.
fn givers(host: &dyn ServerHost, level: LevelRef, pipe: Pipe, start: [i32; 3], from: [i32; 3]) -> Vec<([i32; 3], Direction)> {
    let pulled = which(host, level, pipe, End::Pulling);
    network(host, level, pipe, &[start]).into_iter().filter(|&(q, side)| q != from && !pulled.contains(&end_of(q, side))).collect()
}

/// The block a pulling end pulls from now, and its side there; `None` if either isn't there.
fn pulled_block(host: &dyn ServerHost, level: LevelRef, pipe: Pipe, at: [i32; 3], i: usize) -> Option<([i32; 3], Direction, String)> {
    let pos = add(at, SIDES[i].0);
    if !crate::is_loaded_at(host, level, at) || !crate::is_loaded_at(host, level, pos) {
        return None;
    }
    if crate::block_at(host, level, at)? != pipe.block() {
        return None;
    }
    let block = crate::block_at(host, level, pos)?;
    (!is_air(&block) && Pipe::of_block(&block).is_none()).then(|| (pos, opposite(SIDES[i].1), block))
}

/// A tick of the energy pipes: each pulling end takes up to its [`energy_rate`] from its block to
/// the giving ends of its network.
pub fn energy_tick(host: &mut dyn ServerHost) {
    let pulling = pulling_ends(host, Pipe::Energy);
    let turn_now = TURN.fetch_add(1, Ordering::Relaxed);
    for (dimension, at, i, upgrade) in &pulling {
        let Some(level) = host.level(dimension) else { continue };
        let Some((pos, side, block)) = pulled_block(host, level, Pipe::Energy, *at, *i) else { continue };
        let pos = &pos;
        let Some(from) = energy_end(host, level, *pos, side, &block) else { continue };
        if Kind::of_block(&block) == Some(Kind::Charger) {
            continue;
        }
        let ends = givers(host, level, Pipe::Energy, *at, *pos);
        let mut left = energy_rate(*upgrade);
        let rate = left;
        for (q, qside) in turn(ends, turn_now) {
            if left == 0 {
                break;
            }
            let Some(qblock) = crate::block_at(host, level, q) else { continue };
            let Some(to) = energy_end(host, level, q, qside, &qblock) else { continue };
            left -= move_between(host, dimension, (&from, *pos), (&to, q), left).min(left);
        }
        if turn_now % 10 == 0 && left < rate {
            show_end(host, level, *pos, side, 0);
        } else if turn_now % 40 == 0 && left == rate {
            show_end(host, level, *pos, side, 2);
        }
    }
}

/// A boiler's second: its power goes into the energy blocks beside it (a cell, another mod's) and
/// to the chargers beside it, as a generator's does. Pipes pull from it only when told to.
pub fn boiler_out(host: &mut dyn ServerHost, level: LevelRef, dimension: &str, pos: [i32; 3]) {
    for (d, dir) in SIDES {
        let q = add(pos, d);
        let Some(block) = crate::block_at(host, level, q) else { continue };
        if Pipe::of_block(&block).is_some() || Kind::of_block(&block) == Some(Kind::Boiler) {
            continue;
        }
        let Some(to) = energy_end(host, level, q, opposite(dir), &block) else { continue };
        move_between(host, dimension, (&EnergyEnd::Machine, pos), (&to, q), u32::MAX);
    }
}

/// A charger's or a boiler's second: it fills from the energy blocks beside it (a cell, another
/// mod's), a boiler with power to heat with.
pub fn machine_in(host: &mut dyn ServerHost, level: LevelRef, dimension: &str, pos: [i32; 3]) {
    for (d, dir) in SIDES {
        let q = add(pos, d);
        let Some(block) = crate::block_at(host, level, q) else { continue };
        if Pipe::of_block(&block).is_some() || Kind::of_block(&block).is_some() {
            continue;
        }
        let Some(from) = energy_end(host, level, q, opposite(dir), &block) else { continue };
        move_between(host, dimension, (&from, q), (&EnergyEnd::Machine, pos), u32::MAX);
    }
}

// ---- Gas ----

/// The furnaces a gas pipe heats a boiler from.
pub const FURNACES: [&str; 3] = ["minecraft:furnace", "minecraft:blast_furnace", "minecraft:smoker"];

/// The burning furnaces and the boilers on the gas pipes from `starts`.
fn gas(host: &dyn ServerHost, level: LevelRef, starts: &[[i32; 3]]) -> (u32, u32) {
    let (mut lit, mut boilers) = (0, 0);
    let mut seen = HashSet::new();
    for (q, _) in network(host, level, Pipe::Gas, starts) {
        if !seen.insert(q) {
            continue;
        }
        match crate::block_at(host, level, q).as_deref() {
            Some(BOILER) => boilers += 1,
            Some(TURBINE) => {}
            Some(b) if FURNACES.contains(&b) => {
                if level.block_property(host, q, "lit").as_deref() == Some("true") {
                    lit += 1;
                }
            }
            _ => {}
        }
    }
    (lit, boilers)
}

/// The boilers a turbine at `pos` takes steam from: those beside it, and those on the gas pipes
/// beside it.
pub fn steam_sources(host: &dyn ServerHost, level: LevelRef, pos: [i32; 3]) -> Vec<[i32; 3]> {
    let mut found: Vec<[i32; 3]> = SIDES
        .iter()
        .map(|&(d, _)| add(pos, d))
        .filter(|&q| crate::block_at(host, level, q).as_deref() == Some(BOILER))
        .collect();
    let starts: Vec<[i32; 3]> = pipes_beside(host, level, Pipe::Gas, pos).into_iter().map(|(q, _)| q).collect();
    if !starts.is_empty() {
        for (q, _) in network(host, level, Pipe::Gas, &starts) {
            if !found.contains(&q) && crate::block_at(host, level, q).as_deref() == Some(BOILER) {
                found.push(q);
            }
        }
    }
    found
}

/// The sides of `pos` in water.
pub fn water_beside(host: &dyn ServerHost, level: LevelRef, pos: [i32; 3]) -> u32 {
    SIDES
        .iter()
        .filter(|&&(d, _)| matches!(crate::block_at(host, level, add(pos, d)).as_deref(), Some("minecraft:water" | "minecraft:bubble_column")))
        .count() as u32
}

/// The heat the burning furnaces on a boiler's gas pipes give it this second: [`FURNACE_HEAT`]
/// each, shared between the boilers on those pipes.
pub fn furnace_warmth(host: &dyn ServerHost, level: LevelRef, pos: [i32; 3]) -> u32 {
    let starts: Vec<[i32; 3]> = pipes_beside(host, level, Pipe::Gas, pos).into_iter().map(|(q, _)| q).collect();
    if starts.is_empty() {
        return 0;
    }
    let (lit, boilers) = gas(host, level, &starts);
    warmth(lit, boilers)
}

fn warmth(lit: u32, boilers: u32) -> u32 {
    lit * FURNACE_HEAT / boilers.max(1)
}

// ---- Items ----

/// The item a resource is, as the Kappa machines name it (a jar of fairies by its jar code).
fn machine_item(host: &dyn ServerHost, resource: &ItemResource) -> String {
    match crate::jars::jar_fairies(host, resource.as_stack()) {
        Some((fairy, count)) => crate::fairies::jar_code(fairy, count),
        None => resource.item().id(host),
    }
}

/// Up to `count` of `resource` into the Kappa machine at `pos`: how many it took.
fn into_machine(host: &mut dyn ServerHost, dimension: &str, pos: [i32; 3], kind: Kind, item: &str, count: u32) -> u32 {
    crate::with_store(host, |s| {
        let i = s.at(kind, dimension, pos);
        let mut took = 0;
        while took < count && s.machines[i].insert(item) {
            took += 1;
        }
        (took, took > 0)
    })
    .unwrap_or(0)
}

/// A tick of the item pipes: each pulling end whose turn it is (by its upgrade, [`item_rate`])
/// takes up to its items from its block to the giving ends of its network.
pub fn item_tick(host: &mut dyn ServerHost, tick: u64) {
    let pulling = pulling_ends(host, Pipe::Item);
    let turn_now = TURN.load(Ordering::Relaxed);
    for (dimension, at, i, upgrade) in &pulling {
        let (rate, every) = item_rate(*upgrade);
        if tick % every != 0 {
            continue;
        }
        let Some(level) = host.level(dimension) else { continue };
        let Some((pos, side, _)) = pulled_block(host, level, Pipe::Item, *at, *i) else { continue };
        let pos = &pos;
        let Some(from) = level.capability(host, &ITEMS, *pos, Some(side)) else { continue };
        let ends = givers(host, level, Pipe::Item, *at, *pos);
        let mut left = rate;
        for (q, qside) in turn(ends, turn_now) {
            if left == 0 {
                break;
            }
            let Some(qblock) = crate::block_at(host, level, q) else { continue };
            match Kind::of_block(&qblock) {
                Some(kind @ (Kind::Extractor | Kind::Boiler)) => {
                    // What the machine takes, one at a time, out of the container.
                    for index in 0..from.size(host) {
                        if left == 0 {
                            break;
                        }
                        let Some(resource) = from.resource(host, index) else { continue };
                        let item = machine_item(host, &resource);
                        let fits = crate::with_store(host, |s| {
                            let i = s.at(kind, dimension, q);
                            (s.machines[i].accepts(&item), false)
                        });
                        if fits != Some(true) {
                            continue;
                        }
                        let came = host
                            .transaction(|host, tx| Ok::<_, ()>(from.extract(host, tx, index, &resource, 1)))
                            .unwrap_or(0);
                        if came == 1 && into_machine(host, dimension, q, kind, &item, 1) == 1 {
                            left -= 1;
                        }
                    }
                }
                Some(_) => {}
                None => {
                    let Some(to) = level.capability(host, &ITEMS, q, Some(qside)) else { continue };
                    let moved = host.transaction(|host, tx| move_resources(host, &from, &to, |_| true, left, tx)).unwrap_or(0);
                    left -= moved.min(left);
                }
            }
        }
        if left < rate {
            show_end(host, level, *pos, side, 1);
        } else if tick % 40 == 0 {
            show_end(host, level, *pos, side, 2);
        }
    }
}

/// `stack` sent down the item pipes beside the block at `pos` (a Kappa Extractor's output): what
/// no block of their networks took.
pub fn deliver(host: &mut dyn ServerHost, level: LevelRef, dimension: &str, pos: [i32; 3], stack: ItemStack) -> Option<ItemStack> {
    let beside = pipes_beside(host, level, Pipe::Item, pos);
    if beside.is_empty() {
        return Some(stack);
    }
    let starts: Vec<[i32; 3]> = beside.iter().map(|&(q, _)| q).collect();
    let pulled = which(host, level, Pipe::Item, End::Pulling);
    let resource = ItemResource::of(&stack);
    let item = machine_item(host, &resource);
    let mut left = stack.count();
    for (q, qside) in turn(network(host, level, Pipe::Item, &starts), TURN.load(Ordering::Relaxed)) {
        if left == 0 || q == pos || pulled.contains(&end_of(q, qside)) {
            continue;
        }
        let Some(qblock) = crate::block_at(host, level, q) else { continue };
        match Kind::of_block(&qblock) {
            Some(kind @ (Kind::Extractor | Kind::Boiler)) => left -= into_machine(host, dimension, q, kind, &item, left).min(left),
            Some(_) => {}
            None => {
                let Some(to) = level.capability(host, &ITEMS, q, Some(qside)) else { continue };
                let went = host.transaction(|host, tx| Ok::<_, ()>(to.insert_any(host, tx, &resource, left))).unwrap_or(0);
                left -= went.min(left);
            }
        }
    }
    if left == 0 { None } else { resource.to_stack(left) }
}

/// Up to `count` of `resource` taken from `from` (its index `index`) and put into the block at `q`
/// (from its side `qside`): a container, or a Kappa Extractor or Boiler that takes it. How many went.
#[allow(clippy::too_many_arguments)]
pub fn send_item(
    host: &mut dyn ServerHost,
    level: LevelRef,
    dimension: &str,
    from: &Capability<dyn mod_api::ResourceHandler<ItemResource>>,
    index: usize,
    resource: &ItemResource,
    (q, qside): ([i32; 3], Direction),
    count: u32,
) -> u32 {
    let Some(qblock) = crate::block_at(host, level, q) else { return 0 };
    match Kind::of_block(&qblock) {
        Some(kind @ (Kind::Extractor | Kind::Boiler)) => {
            let item = machine_item(host, resource);
            let mut went = 0;
            while went < count {
                let fits = crate::with_store(host, |s| {
                    let i = s.at(kind, dimension, q);
                    (s.machines[i].accepts(&item), false)
                });
                if fits != Some(true) {
                    break;
                }
                let came = host.transaction(|host, tx| Ok::<_, ()>(from.extract(host, tx, index, resource, 1))).unwrap_or(0);
                if came != 1 || into_machine(host, dimension, q, kind, &item, 1) != 1 {
                    break;
                }
                went += 1;
            }
            went
        }
        Some(_) => 0,
        None => {
            let Some(to) = level.capability(host, &ITEMS, q, Some(qside)) else { return 0 };
            host.transaction(|host, tx| {
                let got = from.extract(host, tx, index, resource, count);
                if got == 0 {
                    return Ok::<_, ()>(0);
                }
                let put = to.insert_any(host, tx, resource, got).min(got);
                if put < got {
                    let _ = from.insert_any(host, tx, resource, got - put);
                }
                Ok(put)
            })
            .unwrap_or(0)
        }
    }
}

/// The walked networks forgotten and the pipes beside `pos` looked at again: a face's settings changed.
pub fn face_changed(pos: [i32; 3]) {
    look_again();
    look_beside(pos);
}

// ---- The wrench and the upgrades ----

/// The side of the pipe at `pos` a click at `point` is on: the arm, or on its middle the face.
pub fn side_clicked(pos: [i32; 3], point: [f64; 3], face: [i32; 3]) -> usize {
    let off = [0, 1, 2].map(|k| point[k] - f64::from(pos[k]) - 0.5);
    let far = (0..3).max_by(|&a, &b| off[a].abs().total_cmp(&off[b].abs())).unwrap_or(0);
    let mut way = face;
    // Past the middle, which is 6 pixels across.
    if off[far].abs() > 3.0 / 16.0 + 0.005 {
        way = [0; 3];
        way[far] = if off[far] > 0.0 { 1 } else { -1 };
    }
    SIDES.iter().position(|(d, _)| *d == way).unwrap_or(0)
}

/// A block's id as a name: `minecraft:blast_furnace` is `Blast Furnace`.
pub fn title(block: &str) -> String {
    let words = block.rsplit(':').next().unwrap_or(block).split(['_', '/']);
    let cap = |w: &str| w.chars().next().map(|c| c.to_uppercase().collect::<String>() + &w[c.len_utf8()..]).unwrap_or_default();
    words.map(cap).collect::<Vec<_>>().join(" ")
}

fn one(pipe: Pipe) -> &'static str {
    match pipe {
        Pipe::Energy => "Energy pipe",
        Pipe::Item => "Item pipe",
        Pipe::Gas => "Gas pipe",
        Pipe::Cable => "Network cable",
        Pipe::Universal => "Universal pipe",
    }
}

/// A right-click with a pipe upgrade on a pulling end: it goes there (another swaps, the old one
/// given back). `None` when the hand holds no upgrade.
pub fn upgrade_click(host: &mut dyn ServerHost, click: &mod_api::BlockClick<'_>) -> Option<()> {
    let upgrade = Upgrade::of_item(&click.stack?.item().id(host))?;
    let player = host.player(click.player)?;
    let level = player.level(host)?;
    if !crate::fresh_click(click.player) {
        return Some(());
    }
    let here = crate::block_at(host, level, click.pos)?;
    let say = |host: &mut dyn ServerHost, line: String| {
        let _ = player.action_bar(host, mod_api::Text::literal(line));
    };
    let Some(pipe @ (Pipe::Energy | Pipe::Item)) = Pipe::of_block(&here) else {
        say(host, "Use the upgrade on the pulling end of an energy or item pipe".to_owned());
        return Some(());
    };
    let i = side_clicked(click.pos, click.hit.point, click.hit.face);
    let at = (pipe, level.dimension_id().to_owned(), click.pos, i);
    let now = with_marks(host, |m| (m.ends.get(&at).copied(), false)).flatten();
    let Some((End::Pulling, now)) = now else {
        say(host, "This end isn't pulling: set it to Pulling with the Kappa Wrench first".to_owned());
        return Some(());
    };
    if now == Some(upgrade) {
        say(host, format!("It has a {} Pipe Upgrade already", upgrade.name()));
        return Some(());
    }
    if !crate::take_from_hand(host, click.player, click.hand) {
        return Some(());
    }
    with_marks(host, |m| (m.ends.insert(at, (End::Pulling, Some(upgrade))), true));
    if let Some(old) = now {
        crate::give(host, click.player, old.item());
    }
    say(host, format!("{} Pipe Upgrade: this end pulls {}", upgrade.name(), upgrade_line(Some(upgrade))));
    level.play_sound(host, "minecraft:block.smithing_table.use", click.pos.map(|v| f64::from(v) + 0.5), mod_api::SoundSource::Blocks, 0.6, 1.4);
    Some(())
}

/// A right-click with the Kappa Wrench on a pipe: the end clicked goes on to its next mode, or
/// with nothing there, what its network reaches. `None` when the hand holds no wrench.
pub fn wrench_click(host: &mut dyn ServerHost, click: &mod_api::BlockClick<'_>) -> Option<()> {
    if click.stack?.item().id(host) != WRENCH {
        return None;
    }
    let player = host.player(click.player)?;
    let level = player.level(host)?;
    if !crate::fresh_click(click.player) {
        return Some(());
    }
    let dimension = level.dimension_id().to_owned();
    let here = crate::block_at(host, level, click.pos)?;
    let say = |host: &mut dyn ServerHost, line: String| {
        let _ = player.action_bar(host, mod_api::Text::literal(line));
    };
    let Some(pipe) = Pipe::of_block(&here) else {
        if player.is_secondary_use_active(host) == Some(true) {
            crate::faces::open(host, click.player, &dimension, click.pos, click.hit.face, &here);
        } else {
            say(host, "Sneak and right-click a block's face: its face menu. On a pipe's end: its mode".to_owned());
        }
        return Some(());
    };
    let i = side_clicked(click.pos, click.hit.point, click.hit.face);
    let q = add(click.pos, SIDES[i].0);
    let at = (pipe, dimension.clone(), click.pos, i);
    let there = crate::block_at(host, level, q).unwrap_or_default();
    let line = if there == pipe.block() {
        let other = (pipe, dimension.clone(), q, across(i));
        let joined = with_marks(host, |m| {
            let part = m.end(&at) != End::Disconnected && m.end(&other) != End::Disconnected;
            m.set(at, if part { End::Disconnected } else { End::Giving });
            m.set(other, End::Giving);
            (!part, true)
        })?;
        format!("{}s: {}", one(pipe), if joined { "joined again" } else { "parted" })
    } else if joins(host, level, pipe, q, opposite(SIDES[i].1), &there) {
        let (end, back) = with_marks(host, |m| {
            let end = m.end(&at).next(pipe);
            ((end, m.set(at, end)), true)
        })?;
        if let Some(back) = back {
            crate::give(host, click.player, back.item());
        }
        let name = title(&there);
        let carries = matches!(pipe, Pipe::Energy | Pipe::Item);
        let mut line = match end {
            End::Pulling => format!("{}: §6Pulling§r from {name}, {}", one(pipe), upgrade_line(None)),
            End::Giving if carries => format!("{}: §aGiving§r to {name}", one(pipe)),
            End::Giving => format!("{}: §aConnected§r to {name}", one(pipe)),
            End::Disconnected => format!("{}: §cDisconnected§r from {name}", one(pipe)),
        };
        if let Some(back) = back {
            line.push_str(&format!("; its {} Pipe Upgrade comes back", back.name()));
        }
        line
    } else {
        reach_line(host, level, pipe, click.pos)
    };
    look_again();
    settle(host, level, click.pos);
    settle(host, level, q);
    say(host, line);
    Some(())
}

/// What the network of the pipe at `pos` reaches.
fn reach_line(host: &mut dyn ServerHost, level: LevelRef, pipe: Pipe, pos: [i32; 3]) -> String {
    let s = |n: usize| if n == 1 { "" } else { "s" };
    if pipe == Pipe::Gas {
        let (lit, boilers) = gas(host, level, &[pos]);
        let (l, b) = (s(lit as usize), s(boilers as usize));
        return format!("Gas pipes: {lit} burning furnace{l} heating {boilers} boiler{b}, {} heat a second each", warmth(lit, boilers));
    }
    let pulled = which(host, level, pipe, End::Pulling);
    let (mut pulls, mut gives) = (0, 0);
    for (q, side) in network_now(host, level, pipe, &[pos]) {
        let Some(block) = crate::block_at(host, level, q) else { continue };
        if !joins(host, level, pipe, q, side, &block) {
            continue;
        }
        if pulled.contains(&end_of(q, side)) { pulls += 1 } else { gives += 1 }
    }
    match pipe {
        Pipe::Cable => format!("{}: {gives} end{} joined", pipe.name(), s(gives)),
        Pipe::Universal => {
            let joined = network_now(host, level, pipe, &[pos]).iter().any(|(q, _)| crate::block_at(host, level, *q).as_deref() == Some(crate::faces::CONTROLLER));
            format!("{}: {gives} end{} joined, {}", pipe.name(), s(gives), if joined { "§aa Universal Controller feeds them" } else { "§cno Universal Controller: nothing moves" })
        }
        _ => format!("{}: {pulls} end{} pulling, {gives} giving", pipe.name(), s(pulls)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const OW: &str = "minecraft:overworld";

    fn at(pipe: Pipe, pos: [i32; 3], i: usize) -> At {
        (pipe, OW.to_owned(), pos, i)
    }

    #[test]
    fn an_end_goes_giving_pulling_disconnected_and_round() {
        for pipe in [Pipe::Energy, Pipe::Item] {
            assert_eq!(End::default().next(pipe), End::Pulling);
            assert_eq!(End::Pulling.next(pipe), End::Disconnected);
            assert_eq!(End::Disconnected.next(pipe), End::Giving);
        }
        for pipe in [Pipe::Gas, Pipe::Cable] {
            assert_eq!(End::Giving.next(pipe), End::Disconnected);
            assert_eq!(End::Disconnected.next(pipe), End::Giving);
        }
    }

    #[test]
    fn each_end_of_a_pipe_has_its_own_mode_and_it_is_kept() {
        let mut m = Marks::default();
        m.set(at(Pipe::Item, [1, -2, 3], 0), End::Pulling);
        m.set(at(Pipe::Item, [1, -2, 3], 4), End::Disconnected);
        assert_eq!(m.end(&at(Pipe::Item, [1, -2, 3], 1)), End::Giving);
        assert_eq!(m.end(&at(Pipe::Energy, [1, -2, 3], 0)), End::Giving);
        assert_eq!(m.which(Pipe::Item, OW, End::Disconnected), HashSet::from([([1, -2, 3], 4)]));
        assert_eq!(m.pulling(Pipe::Item), [(OW.to_owned(), [1, -2, 3], 0, None)]);
        assert_eq!(Marks::decode(&m.encode()), m);
        m.set(at(Pipe::Item, [1, -2, 3], 0), End::Giving);
        m.set(at(Pipe::Item, [1, -2, 3], 4), End::Giving);
        assert_eq!(m, Marks::default());
    }

    #[test]
    fn an_end_that_stops_pulling_gives_its_upgrade_back() {
        let a = at(Pipe::Energy, [1, 2, 3], 2);
        let mut m = Marks::default();
        m.ends.insert(a.clone(), (End::Pulling, Some(Upgrade::Advanced)));
        assert_eq!(Marks::decode(&m.encode()), m);
        assert_eq!(m.set(a.clone(), End::Pulling), None);
        assert_eq!(m.ends[&a].1, Some(Upgrade::Advanced));
        assert_eq!(m.set(a.clone(), End::Disconnected), Some(Upgrade::Advanced));
        assert_eq!(m.set(a, End::Giving), None);
    }

    #[test]
    fn an_older_save_keeps_its_settings_until_its_pipes_take_them() {
        let m = Marks::decode("E\tminecraft:overworld\t1\t2\t3\nI\tminecraft:overworld\t1\t2\t3\nU\tminecraft:overworld\t1\t2\t3\t3\nX\tI\tminecraft:the_nether\t-4\t5\t6\njunk\n");
        assert!(m.ends.is_empty());
        let old = |pipe, d: &str, block, end, upgrade| Old { pipe, dimension: d.to_owned(), block, end, upgrade };
        assert_eq!(m.old, [
            old(Pipe::Energy, OW, [1, 2, 3], End::Pulling, Some(Upgrade::Advanced)),
            old(Pipe::Item, OW, [1, 2, 3], End::Pulling, None),
            old(Pipe::Item, "minecraft:the_nether", [-4, 5, 6], End::Disconnected, None),
        ]);
        assert_eq!(Marks::decode(&m.encode()), m);
    }

    #[test]
    fn a_click_finds_the_end_it_is_on() {
        let p = [10, -5, 3];
        let hit = |x: f64, y: f64, z: f64, face| side_clicked(p, [10.0 + x / 16.0, -5.0 + y / 16.0, 3.0 + z / 16.0], face);
        // The top of the arm to the north, the rim of its plate, and the middle's own faces.
        assert_eq!(SIDES[hit(8.0, 11.0, 2.0, [0, 1, 0])].1, Direction::North);
        assert_eq!(SIDES[hit(4.0, 8.0, 0.5, [-1, 0, 0])].1, Direction::North);
        assert_eq!(SIDES[hit(14.0, 5.0, 8.0, [0, -1, 0])].1, Direction::East);
        assert_eq!(SIDES[hit(8.0, 1.0, 5.0, [0, 0, -1])].1, Direction::Down);
        assert_eq!(SIDES[hit(6.0, 11.0, 7.0, [0, 1, 0])].1, Direction::Up);
        assert_eq!(SIDES[hit(8.0, 9.0, 11.0, [0, 0, 1])].1, Direction::South);
    }

    #[test]
    fn a_blocks_side_and_its_pipes_end_meet() {
        for (i, (d, dir)) in SIDES.into_iter().enumerate() {
            assert_eq!(SIDES[across(i)].1, opposite(dir));
            assert_eq!(end_of(add([7, 8, 9], d), opposite(dir)), ([7, 8, 9], i));
        }
        assert_eq!(title("minecraft:blast_furnace"), "Blast Furnace");
    }

    #[test]
    fn upgrades_go_faster_step_by_step() {
        let mut last = (energy_rate(None), item_rate(None).0 as f64 / item_rate(None).1 as f64);
        for u in Upgrade::ALL {
            let now = (energy_rate(Some(u)), item_rate(Some(u)).0 as f64 / item_rate(Some(u)).1 as f64);
            assert!(now.0 > last.0 && now.1 > last.1, "{u:?}");
            assert_eq!(Upgrade::of_item(u.item()), Some(u));
            last = now;
        }
        assert_eq!(item_rate(Some(Upgrade::Ultimate)), (64, 1), "Pipez's ultimate");
        assert_eq!(upgrade_line(None), "6,400 FE a tick, 8 items every 10 ticks");
    }

    #[test]
    fn each_block_gets_its_turn_first() {
        assert_eq!(turn(vec![1, 2, 3], 4), vec![2, 3, 1]);
        assert!(turn(Vec::<u8>::new(), 3).is_empty());
    }

    #[test]
    fn furnaces_share_their_heat_between_boilers() {
        assert_eq!(warmth(0, 1), 0);
        assert_eq!(warmth(1, 1), FURNACE_HEAT);
        assert_eq!(warmth(3, 2), 3 * FURNACE_HEAT / 2);
        assert_eq!(warmth(2, 0), 2 * FURNACE_HEAT);
        assert_eq!(Pipe::from_code(Pipe::Gas.code()), Some(Pipe::Gas));
        assert_eq!(Pipe::of_block(GAS_PIPE), Some(Pipe::Gas));
    }

    #[test]
    fn sides_face_each_other() {
        for (d, dir) in SIDES {
            let back = SIDES.iter().find(|(e, _)| *e == d.map(|v| -v)).map(|&(_, o)| o);
            assert_eq!(back, Some(opposite(dir)));
        }
    }
}
