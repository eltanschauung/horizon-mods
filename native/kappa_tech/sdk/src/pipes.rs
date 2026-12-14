//! Kappa pipes, after Pipez: an energy pipe and an item pipe that join to one another and to the
//! blocks beside them.
//!
//! As in Pipez, pipes pull only from the blocks they are told to. Right-click a block beside a
//! pipe with the Kappa Wrench and the pipes there pull from it; again, and they are disconnected
//! from it (their arm to it goes, and nothing goes in or out there); again, and they are back to
//! normal. What a pipe pulls goes to every other block its network touches, turn about. A pipe
//! end that pulls shows it: sparks or swirls while something moves, a wisp of smoke while it
//! waits for something to pull.
//!
//! - The energy pipe moves up to 6,400 FE a tick from each block it pulls from (a Kappa Cell's
//!   rate), through the game's energy: Kappa Cells and other mods' energy blocks. A Kappa Boiler
//!   can be pulled from too, and Doll Chargers take what reaches them.
//! - The item pipe moves up to 8 items each half second from each container it pulls from, into
//!   other containers, and into the Kappa Extractor and Boiler what they take. A Kappa Extractor
//!   with an item pipe beside it sends what it makes down the pipe instead of dropping it.
//!
//! - Pipe upgrades, after Pipez's: used on a block the pipes pull from, one speeds what they pull
//!   from it (the energy and the item pipes alike). A better one swaps in and gives the old back;
//!   the last pipe told to stop pulling from the block gives it back too.
//!
//! The blocks pipes pull from, and their upgrades, are kept in `<world>/kappa_tech/pipes.tsv`.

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

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Pipe {
    Energy,
    Item,
    Gas,
    /// The Kappa Terminal's network cable: it carries nothing, it joins containers to a terminal.
    Cable,
}

impl Pipe {
    pub fn of_block(block: &str) -> Option<Self> {
        match block {
            ENERGY_PIPE => Some(Self::Energy),
            ITEM_PIPE => Some(Self::Item),
            GAS_PIPE => Some(Self::Gas),
            crate::terminal::CABLE => Some(Self::Cable),
            _ => None,
        }
    }

    pub fn block(self) -> &'static str {
        match self {
            Self::Energy => ENERGY_PIPE,
            Self::Item => ITEM_PIPE,
            Self::Gas => GAS_PIPE,
            Self::Cable => crate::terminal::CABLE,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Energy => "Energy pipes",
            Self::Item => "Item pipes",
            Self::Gas => "Gas pipes",
            Self::Cable => "Network cables",
        }
    }

    fn code(self) -> &'static str {
        match self {
            Self::Energy => "E",
            Self::Item => "I",
            Self::Gas => "G",
            Self::Cable => "C",
        }
    }

    fn from_code(code: &str) -> Option<Self> {
        match code {
            "E" => Some(Self::Energy),
            "I" => Some(Self::Item),
            "G" => Some(Self::Gas),
            "C" => Some(Self::Cable),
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

// ---- The blocks pipes pull from ----

#[derive(Debug, Default, PartialEq)]
pub struct Marks {
    pub marks: Vec<(Pipe, String, [i32; 3])>,
    /// The blocks pipes are disconnected from, by the wrench.
    pub cuts: Vec<(Pipe, String, [i32; 3])>,
    /// The upgrades on blocks the pipes pull from, shared by every kind of pipe pulling there.
    pub upgrades: Vec<(String, [i32; 3], Upgrade)>,
}

impl Marks {
    pub fn has(&self, pipe: Pipe, dimension: &str, pos: [i32; 3]) -> bool {
        self.marks.iter().any(|(p, d, q)| *p == pipe && d == dimension && *q == pos)
    }

    /// Pipes of `pipe` pull from the block at `pos` now, or stop: whether they pull now.
    pub fn toggle(&mut self, pipe: Pipe, dimension: &str, pos: [i32; 3]) -> bool {
        let before = self.marks.len();
        self.marks.retain(|(p, d, q)| !(*p == pipe && d == dimension && *q == pos));
        if self.marks.len() < before {
            return false;
        }
        self.marks.push((pipe, dimension.to_owned(), pos));
        true
    }

    pub fn is_cut(&self, pipe: Pipe, dimension: &str, pos: [i32; 3]) -> bool {
        self.cuts.iter().any(|(p, d, q)| *p == pipe && d == dimension && *q == pos)
    }

    /// The wrench's turn, as Pipez's: normal, then pulling, then disconnected, then normal.
    pub fn cycle(&mut self, pipe: Pipe, dimension: &str, pos: [i32; 3]) -> End {
        if self.has(pipe, dimension, pos) {
            self.remove(pipe, dimension, pos);
            self.cuts.push((pipe, dimension.to_owned(), pos));
            End::Disconnected
        } else if self.is_cut(pipe, dimension, pos) {
            self.cuts.retain(|(p, d, q)| !(*p == pipe && d == dimension && *q == pos));
            End::Normal
        } else {
            self.marks.push((pipe, dimension.to_owned(), pos));
            End::Pulling
        }
    }

    pub fn cuts_of(&self, pipe: Pipe, dimension: &str) -> HashSet<[i32; 3]> {
        self.cuts.iter().filter(|(p, d, _)| *p == pipe && d == dimension).map(|&(_, _, q)| q).collect()
    }

    pub fn remove(&mut self, pipe: Pipe, dimension: &str, pos: [i32; 3]) {
        self.marks.retain(|(p, d, q)| !(*p == pipe && d == dimension && *q == pos));
    }

    pub fn of(&self, pipe: Pipe) -> Vec<(String, [i32; 3])> {
        self.marks.iter().filter(|(p, _, _)| *p == pipe).map(|(_, d, q)| (d.clone(), *q)).collect()
    }

    /// The blocks pipes of `pipe` pull from, with their upgrades.
    pub fn of_upgraded(&self, pipe: Pipe) -> Vec<(String, [i32; 3], Option<Upgrade>)> {
        self.of(pipe).into_iter().map(|(d, q)| { let u = self.upgrade(&d, q); (d, q, u) }).collect()
    }

    pub fn upgrade(&self, dimension: &str, pos: [i32; 3]) -> Option<Upgrade> {
        self.upgrades.iter().find(|(d, q, _)| d == dimension && *q == pos).map(|&(_, _, u)| u)
    }

    /// Puts `upgrade` on the block at `pos`: the one it had before.
    pub fn set_upgrade(&mut self, dimension: &str, pos: [i32; 3], upgrade: Upgrade) -> Option<Upgrade> {
        let old = self.take_upgrade(dimension, pos);
        self.upgrades.push((dimension.to_owned(), pos, upgrade));
        old
    }

    fn take_upgrade(&mut self, dimension: &str, pos: [i32; 3]) -> Option<Upgrade> {
        let i = self.upgrades.iter().position(|(d, q, _)| d == dimension && *q == pos)?;
        Some(self.upgrades.remove(i).2)
    }

    /// The upgrade of a block no pipe pulls from any more, taken off it to give back.
    pub fn orphan_upgrade(&mut self, dimension: &str, pos: [i32; 3]) -> Option<Upgrade> {
        if self.marks.iter().any(|(_, d, q)| d == dimension && *q == pos) {
            return None;
        }
        self.take_upgrade(dimension, pos)
    }

    /// `pipe dimension x y z` a line, tab-separated; an upgrade `U dimension x y z level`.
    pub fn encode(&self) -> String {
        let marks = self.marks.iter().map(|(p, d, q)| format!("{}\t{d}\t{}\t{}\t{}\n", p.code(), q[0], q[1], q[2]));
        let upgrades = self.upgrades.iter().map(|(d, q, u)| format!("U\t{d}\t{}\t{}\t{}\t{}\n", q[0], q[1], q[2], u.code()));
        let cuts = self.cuts.iter().map(|(p, d, q)| format!("X\t{}\t{d}\t{}\t{}\t{}\n", p.code(), q[0], q[1], q[2]));
        marks.chain(upgrades).chain(cuts).collect()
    }

    pub fn decode(text: &str) -> Self {
        let mut out = Self::default();
        for line in text.lines() {
            let f: Vec<&str> = line.split('\t').collect();
            let pos = |x: &str, y: &str, z: &str| Some([x.parse().ok()?, y.parse().ok()?, z.parse().ok()?]);
            match f.as_slice() {
                [p, d, x, y, z] => {
                    if let (Some(pipe), Some(q)) = (Pipe::from_code(p), pos(x, y, z)) {
                        out.marks.push((pipe, (*d).to_owned(), q));
                    }
                }
                ["X", p, d, x, y, z] => {
                    if let (Some(pipe), Some(q)) = (Pipe::from_code(p), pos(x, y, z)) {
                        out.cuts.push((pipe, (*d).to_owned(), q));
                    }
                }
                ["U", d, x, y, z, u] => {
                    if let (Some(q), Some(u)) = (pos(x, y, z), Upgrade::from_code(u)) {
                        out.upgrades.push(((*d).to_owned(), q, u));
                    }
                }
                _ => {}
            }
        }
        out
    }
}

/// What a pipe end does with the block it touches.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum End {
    Normal,
    Pulling,
    Disconnected,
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

/// A network's ends, walked now.
pub fn network_now(host: &dyn ServerHost, level: LevelRef, pipe: Pipe, starts: &[[i32; 3]]) -> Vec<([i32; 3], Direction)> {
    let mut seen: HashSet<[i32; 3]> = starts.iter().copied().collect();
    let mut queue: VecDeque<[i32; 3]> = starts.iter().copied().collect();
    let mut ends = Vec::new();
    let mut found: HashSet<([i32; 3], Direction)> = HashSet::new();
    let cut = with_marks(host, |m| (m.cuts_of(pipe, level.dimension_id()), false)).unwrap_or_default();
    while let Some(p) = queue.pop_front() {
        for (d, dir) in SIDES {
            let q = add(p, d);
            if seen.contains(&q) || !crate::is_loaded_at(host, level, q) {
                continue;
            }
            let Some(block) = crate::block_at(host, level, q) else { continue };
            if block == pipe.block() {
                if seen.len() < MAX_PIPES {
                    seen.insert(q);
                    queue.push_back(q);
                }
            } else if !is_air(&block) && Pipe::of_block(&block).is_none() && !cut.contains(&q) && found.insert((q, opposite(dir))) {
                ends.push((q, opposite(dir)));
            }
        }
    }
    ends
}

fn is_air(block: &str) -> bool {
    matches!(block, "minecraft:air" | "minecraft:cave_air" | "minecraft:void_air")
}

/// The pipes of `pipe` beside `pos`, and the side of `pos` each is on.
fn pipes_beside(host: &dyn ServerHost, level: LevelRef, pipe: Pipe, pos: [i32; 3]) -> Vec<([i32; 3], Direction)> {
    SIDES
        .iter()
        .map(|&(d, dir)| (add(pos, d), dir))
        .filter(|&(q, _)| crate::block_at(host, level, q).as_deref() == Some(pipe.block()))
        .collect()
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

/// The arms of the pipes beside blocks they are disconnected from, taken off (the game puts
/// them back when a neighbour changes; this, each second, takes them off again).
pub fn cut_arms(host: &mut dyn ServerHost) {
    let cuts = with_marks(host, |m| (m.cuts.clone(), false)).unwrap_or_default();
    for (pipe, dimension, pos) in cuts {
        let Some(level) = host.level(&dimension) else { continue };
        if !crate::is_loaded_at(host, level, pos) {
            continue;
        }
        if crate::block_at(host, level, pos).is_none_or(|b| is_air(&b)) {
            with_marks(host, |m| {
                m.cuts.retain(|(p, d, q)| !(*p == pipe && *d == dimension && *q == pos));
                ((), true)
            });
            continue;
        }
        for (q, side) in pipes_beside(host, level, pipe, pos) {
            let arm = direction_name(opposite(side));
            let Some(state) = level.block_state(host, q) else { continue };
            let cut = {
                let states = mod_api::HostBlockStates::block_states(&*host);
                if state.property(&states, arm).ok().flatten() != Some("true") {
                    continue;
                }
                let Ok(cut) = state.with(&states, arm, "false") else { continue };
                cut
            };
            let _ = level.set_block(host, q, cut, mod_api::BlockUpdateFlags::CLIENTS);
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

/// A tick of the energy pipes: each block they pull from gives up to its [`energy_rate`] to the
/// other blocks of its networks.
pub fn energy_tick(host: &mut dyn ServerHost) {
    let upgraded = with_marks(host, |m| (m.of_upgraded(Pipe::Energy), false)).unwrap_or_default();
    let marks: Vec<(String, [i32; 3])> = upgraded.iter().map(|(d, q, _)| (d.clone(), *q)).collect();
    let turn_now = TURN.fetch_add(1, Ordering::Relaxed);
    for (dimension, pos, upgrade) in &upgraded {
        let Some(level) = host.level(dimension) else { continue };
        if !crate::is_loaded_at(host, level, *pos) {
            continue;
        }
        let Some(block) = crate::block_at(host, level, *pos) else { continue };
        if is_air(&block) {
            forget(host, level, Pipe::Energy, dimension, *pos);
            continue;
        }
        let beside = pipes_beside(host, level, Pipe::Energy, *pos);
        let Some(&(_, side)) = beside.first() else { continue };
        let Some(from) = energy_end(host, level, *pos, side, &block) else { continue };
        if Kind::of_block(&block) == Some(Kind::Charger) {
            continue;
        }
        let starts: Vec<[i32; 3]> = beside.iter().map(|&(q, _)| q).collect();
        let pulled: HashSet<[i32; 3]> = marks.iter().filter(|(d, _)| d == dimension).map(|&(_, q)| q).collect();
        let ends: Vec<_> = network(host, level, Pipe::Energy, &starts).into_iter().filter(|(q, _)| !pulled.contains(q)).collect();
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

/// A tick of the item pipes: each container they pull from whose turn it is (by its upgrade,
/// [`item_rate`]) gives up to its items to the other blocks of its networks.
pub fn item_tick(host: &mut dyn ServerHost, tick: u64) {
    let upgraded = with_marks(host, |m| (m.of_upgraded(Pipe::Item), false)).unwrap_or_default();
    let marks: Vec<(String, [i32; 3])> = upgraded.iter().map(|(d, q, _)| (d.clone(), *q)).collect();
    let turn_now = TURN.load(Ordering::Relaxed);
    for (dimension, pos, upgrade) in &upgraded {
        let (rate, every) = item_rate(*upgrade);
        if tick % every != 0 {
            continue;
        }
        let Some(level) = host.level(dimension) else { continue };
        if !crate::is_loaded_at(host, level, *pos) {
            continue;
        }
        let Some(block) = crate::block_at(host, level, *pos) else { continue };
        if is_air(&block) {
            forget(host, level, Pipe::Item, dimension, *pos);
            continue;
        }
        let beside = pipes_beside(host, level, Pipe::Item, *pos);
        let Some(&(_, side)) = beside.first() else { continue };
        let Some(from) = level.capability(host, &ITEMS, *pos, Some(side)) else { continue };
        let starts: Vec<[i32; 3]> = beside.iter().map(|&(q, _)| q).collect();
        let pulled: HashSet<[i32; 3]> = marks.iter().filter(|(d, _)| d == dimension).map(|&(_, q)| q).collect();
        let ends: Vec<_> = network(host, level, Pipe::Item, &starts).into_iter().filter(|(q, _)| !pulled.contains(q)).collect();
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
    let pulled: HashSet<[i32; 3]> =
        with_marks(host, |m| (m.of(Pipe::Item), false)).unwrap_or_default().into_iter().filter(|(d, _)| d == dimension).map(|(_, q)| q).collect();
    let resource = ItemResource::of(&stack);
    let item = machine_item(host, &resource);
    let mut left = stack.count();
    for (q, qside) in turn(network(host, level, Pipe::Item, &starts), TURN.load(Ordering::Relaxed)) {
        if left == 0 || q == pos || pulled.contains(&q) {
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

/// The pipes stop pulling from a block that is gone; its upgrade, if no pipe pulls from it now,
/// drops where it stood.
fn forget(host: &mut dyn ServerHost, level: LevelRef, pipe: Pipe, dimension: &str, pos: [i32; 3]) {
    let upgrade = with_marks(host, |m| {
        m.remove(pipe, dimension, pos);
        (m.orphan_upgrade(dimension, pos), true)
    })
    .flatten();
    if let Some(stack) = upgrade.and_then(|u| crate::stack_of(host, u.item())) {
        crate::drop_stack(host, level, pos, stack);
    }
}

// ---- Upgrades ----

/// A right-click with a pipe upgrade on a block the pipes pull from: it goes on the block (a
/// better or worse one swaps, the old one given back). `None` when the hand holds no upgrade.
pub fn upgrade_click(host: &mut dyn ServerHost, click: &mod_api::BlockClick<'_>) -> Option<()> {
    let upgrade = Upgrade::of_item(&click.stack?.item().id(host))?;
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
    if Pipe::of_block(&here).is_some() {
        say(host, "Use the upgrade on the block the pipes pull from, not on the pipe".to_owned());
        return Some(());
    }
    let (pulled, now) = with_marks(host, |m| {
        let pulled = [Pipe::Energy, Pipe::Item].into_iter().any(|p| m.has(p, &dimension, click.pos));
        ((pulled, m.upgrade(&dimension, click.pos)), false)
    })?;
    if !pulled {
        say(host, "Tell the energy or item pipes to pull from it with the Kappa Wrench first".to_owned());
        return Some(());
    }
    if now == Some(upgrade) {
        say(host, format!("It has a {} Pipe Upgrade already", upgrade.name()));
        return Some(());
    }
    if !crate::take_from_hand(host, click.player, click.hand) {
        return Some(());
    }
    let old = with_marks(host, |m| (m.set_upgrade(&dimension, click.pos, upgrade), true)).flatten();
    if let Some(old) = old {
        crate::give(host, click.player, old.item());
    }
    say(host, format!("{} Pipe Upgrade: the pipes pull {}", upgrade.name(), upgrade_line(Some(upgrade))));
    level.play_sound(host, "minecraft:block.smithing_table.use", click.pos.map(|v| f64::from(v) + 0.5), mod_api::SoundSource::Blocks, 0.6, 1.4);
    Some(())
}

// ---- The wrench ----

/// A right-click with the Kappa Wrench: on a block beside pipes, the pipes there pull from it (or
/// stop); on a pipe, what its network reaches. `None` when the hand holds no wrench.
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
    if here == GAS_PIPE {
        let (lit, boilers) = gas(host, level, &[click.pos]);
        let s = |n: u32| if n == 1 { "" } else { "s" };
        say(host, format!("Gas pipes: {lit} burning furnace{} heating {boilers} boiler{}, {} heat a second each", s(lit), s(boilers), warmth(lit, boilers)));
        return Some(());
    }
    if let Some(pipe) = Pipe::of_block(&here) {
        let ends = network_now(host, level, pipe, &[click.pos]);
        let pulled = with_marks(host, |m| (ends.iter().filter(|(q, _)| m.has(pipe, &dimension, *q)).count(), false)).unwrap_or(0);
        if pipe == Pipe::Cable {
            say(host, format!("{}: {} block{} joined", pipe.name(), ends.len(), if ends.len() == 1 { "" } else { "s" }));
            return Some(());
        }
        say(host, format!("{}: {} block{} joined, pulling from {pulled}", pipe.name(), ends.len(), if ends.len() == 1 { "" } else { "s" }));
        return Some(());
    }
    let kinds: Vec<Pipe> =
        [Pipe::Energy, Pipe::Item].into_iter().filter(|&p| !pipes_beside(host, level, p, click.pos).is_empty()).collect();
    if kinds.is_empty() {
        say(host, "Put a Kappa pipe beside it first, then use the wrench on it".to_owned());
        return Some(());
    }
    let name = crate::machines::Kind::of_block(&here).map_or_else(|| "this block".to_owned(), |k| format!("the {}", k.name()));
    let mut said = Vec::new();
    let mut cut = false;
    for pipe in kinds {
        let end = with_marks(host, |m| (m.cycle(pipe, &dimension, click.pos), true)).unwrap_or(End::Normal);
        cut |= end == End::Disconnected;
        said.push(format!("{} {name}", match end {
            End::Pulling => format!("{} now pull from", pipe.name()),
            End::Disconnected => format!("{} are disconnected from", pipe.name()),
            End::Normal => format!("{} are back to normal with", pipe.name()),
        }));
    }
    if cut {
        cut_arms(host);
    } else {
        // The arms come back: a shape update from the block makes the pipes look again.
        let beside: Vec<_> = [Pipe::Energy, Pipe::Item].into_iter().flat_map(|p| pipes_beside(host, level, p, click.pos)).collect();
        for (q, _) in beside {
            if let Some(state) = level.block_state(host, q) {
                let _ = level.set_block(host, q, state, mod_api::BlockUpdateFlags::CLIENTS | mod_api::BlockUpdateFlags::NEIGHBORS);
            }
        }
    }
    let (upgrade, back) = with_marks(host, |m| {
        let back = m.orphan_upgrade(&dimension, click.pos);
        ((m.upgrade(&dimension, click.pos), back), back.is_some())
    })
    .unwrap_or((None, None));
    if let Some(back) = back {
        crate::give(host, click.player, back.item());
        said.push(format!("its {} Pipe Upgrade comes back", back.name()));
    } else if upgrade.is_some() || said.iter().any(|s| s.contains("now pull")) {
        said.push(upgrade_line(upgrade));
    }
    say(host, said.join("; "));
    Some(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_wrench_turns_pulling_disconnected_normal_and_it_is_kept() {
        let mut m = Marks::default();
        let (w, q) = ("minecraft:overworld", [1, 2, 3]);
        assert_eq!(m.cycle(Pipe::Item, w, q), End::Pulling);
        assert!(m.has(Pipe::Item, w, q));
        assert_eq!(m.cycle(Pipe::Item, w, q), End::Disconnected);
        assert!(!m.has(Pipe::Item, w, q) && m.is_cut(Pipe::Item, w, q));
        assert!(!m.is_cut(Pipe::Energy, w, q));
        assert_eq!(Marks::decode(&m.encode()), m);
        assert_eq!(m.cycle(Pipe::Item, w, q), End::Normal);
        assert_eq!(m, Marks::default());
    }

    #[test]
    fn the_wrench_marks_and_unmarks_and_the_marks_are_kept() {
        let mut m = Marks::default();
        assert!(m.toggle(Pipe::Energy, "minecraft:overworld", [1, 2, 3]));
        assert!(m.toggle(Pipe::Item, "minecraft:overworld", [1, 2, 3]));
        assert!(m.toggle(Pipe::Energy, "minecraft:the_nether", [-4, 5, 6]));
        assert!(m.has(Pipe::Energy, "minecraft:overworld", [1, 2, 3]));
        assert_eq!(Marks::decode(&m.encode()), m);
        assert!(!m.toggle(Pipe::Energy, "minecraft:overworld", [1, 2, 3]));
        assert!(!m.has(Pipe::Energy, "minecraft:overworld", [1, 2, 3]));
        assert_eq!(m.of(Pipe::Item), vec![("minecraft:overworld".to_owned(), [1, 2, 3])]);
        assert!(Marks::decode("junk\nX\tw\t1\t2\t3\n").marks.is_empty());
    }

    #[test]
    fn upgrades_go_on_blocks_swap_and_come_back_with_the_last_pipe() {
        let ow = "minecraft:overworld";
        let mut m = Marks::default();
        m.toggle(Pipe::Energy, ow, [1, 2, 3]);
        m.toggle(Pipe::Item, ow, [1, 2, 3]);
        assert_eq!(m.set_upgrade(ow, [1, 2, 3], Upgrade::Basic), None);
        assert_eq!(m.set_upgrade(ow, [1, 2, 3], Upgrade::Advanced), Some(Upgrade::Basic));
        assert_eq!(m.of_upgraded(Pipe::Item), vec![(ow.to_owned(), [1, 2, 3], Some(Upgrade::Advanced))]);
        assert_eq!(Marks::decode(&m.encode()), m);
        // A marks file from before upgrades still reads.
        assert_eq!(Marks::decode("E\tminecraft:overworld\t1\t2\t3\n").marks.len(), 1);
        m.toggle(Pipe::Energy, ow, [1, 2, 3]);
        assert_eq!(m.orphan_upgrade(ow, [1, 2, 3]), None, "the item pipes still pull from it");
        m.toggle(Pipe::Item, ow, [1, 2, 3]);
        assert_eq!(m.orphan_upgrade(ow, [1, 2, 3]), Some(Upgrade::Advanced));
        assert_eq!(m.upgrade(ow, [1, 2, 3]), None);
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
