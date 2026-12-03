//! Kappa pipes, after Pipez: an energy pipe and an item pipe that join to one another and to the
//! blocks beside them.
//!
//! As in Pipez, pipes pull only from the blocks they are told to: right-click a block beside a
//! pipe with the Kappa Wrench and the pipes there pull from it (again, and they stop). What a
//! pipe pulls goes to every other block its network touches, turn about.
//!
//! - The energy pipe moves up to 6,400 FE a tick from each block it pulls from (a Kappa Cell's
//!   rate), through the game's energy: Kappa Cells and other mods' energy blocks. A Kappa Boiler
//!   can be pulled from too, and Doll Chargers take what reaches them.
//! - The item pipe moves up to 8 items each half second from each container it pulls from, into
//!   other containers, and into the Kappa Extractor and Boiler what they take. A Kappa Extractor
//!   with an item pipe beside it sends what it makes down the pipe instead of dropping it.
//!
//! The blocks pipes pull from are kept in `<world>/kappa_tech/pipes.tsv`.

use std::collections::{HashSet, VecDeque};
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{LazyLock, Mutex};

use mod_api::{
    Capability, Direction, ENERGY, EnergyHandler, HostTransaction, ITEMS, ItemResource, ItemStack, LevelRef,
    ServerHost, move_energy, move_resources,
};

use crate::machines::{BOILER, ENERGY_PIPE, TURBINE, FURNACE_HEAT, GAS_PIPE, ITEM_PIPE, Kind, WRENCH};

/// What one energy pipe network moves from one block in a tick.
pub const ENERGY_RATE: u32 = 6_400;
/// What one item pipe network moves from one container each time it moves.
pub const ITEM_RATE: u32 = 8;
/// How often item pipes move, in ticks.
pub const ITEM_EVERY: u64 = 10;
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

    pub fn remove(&mut self, pipe: Pipe, dimension: &str, pos: [i32; 3]) {
        self.marks.retain(|(p, d, q)| !(*p == pipe && d == dimension && *q == pos));
    }

    pub fn of(&self, pipe: Pipe) -> Vec<(String, [i32; 3])> {
        self.marks.iter().filter(|(p, _, _)| *p == pipe).map(|(_, d, q)| (d.clone(), *q)).collect()
    }

    /// `pipe dimension x y z` a line, tab-separated.
    pub fn encode(&self) -> String {
        self.marks.iter().map(|(p, d, q)| format!("{}\t{d}\t{}\t{}\t{}\n", p.code(), q[0], q[1], q[2])).collect()
    }

    pub fn decode(text: &str) -> Self {
        let marks = text
            .lines()
            .filter_map(|line| {
                let f: Vec<&str> = line.split('\t').collect();
                let [p, d, x, y, z] = f.as_slice() else { return None };
                Some((Pipe::from_code(p)?, (*d).to_owned(), [x.parse().ok()?, y.parse().ok()?, z.parse().ok()?]))
            })
            .collect();
        Self { marks }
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
pub fn network(host: &dyn ServerHost, level: LevelRef, pipe: Pipe, starts: &[[i32; 3]]) -> Vec<([i32; 3], Direction)> {
    let mut seen: HashSet<[i32; 3]> = starts.iter().copied().collect();
    let mut queue: VecDeque<[i32; 3]> = starts.iter().copied().collect();
    let mut ends = Vec::new();
    let mut found: HashSet<([i32; 3], Direction)> = HashSet::new();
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
            } else if !is_air(&block) && Pipe::of_block(&block).is_none() && found.insert((q, opposite(dir))) {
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
        Some(Kind::Boiler | Kind::Charger | Kind::Turbine) => Some(EnergyEnd::Machine),
        Some(_) => None,
        None => level.capability(host, &ENERGY, pos, Some(side)).map(EnergyEnd::Game),
    }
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

/// A tick of the energy pipes: each block they pull from gives up to [`ENERGY_RATE`] to the other
/// blocks of its networks.
pub fn energy_tick(host: &mut dyn ServerHost) {
    let marks = with_marks(host, |m| (m.of(Pipe::Energy), false)).unwrap_or_default();
    let turn_now = TURN.fetch_add(1, Ordering::Relaxed);
    for (dimension, pos) in &marks {
        let Some(level) = host.level(dimension) else { continue };
        if !crate::is_loaded_at(host, level, *pos) {
            continue;
        }
        let Some(block) = crate::block_at(host, level, *pos) else { continue };
        if is_air(&block) {
            with_marks(host, |m| (m.remove(Pipe::Energy, dimension, *pos), true));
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
        let mut left = ENERGY_RATE;
        for (q, qside) in turn(ends, turn_now) {
            if left == 0 {
                break;
            }
            let Some(qblock) = crate::block_at(host, level, q) else { continue };
            let Some(to) = energy_end(host, level, q, qside, &qblock) else { continue };
            left -= move_between(host, dimension, (&from, *pos), (&to, q), left).min(left);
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

/// A half second of the item pipes: each container they pull from gives up to [`ITEM_RATE`]
/// items to the other blocks of its networks.
pub fn item_tick(host: &mut dyn ServerHost) {
    let marks = with_marks(host, |m| (m.of(Pipe::Item), false)).unwrap_or_default();
    let turn_now = TURN.load(Ordering::Relaxed);
    for (dimension, pos) in &marks {
        let Some(level) = host.level(dimension) else { continue };
        if !crate::is_loaded_at(host, level, *pos) {
            continue;
        }
        let Some(block) = crate::block_at(host, level, *pos) else { continue };
        if is_air(&block) {
            with_marks(host, |m| (m.remove(Pipe::Item, dimension, *pos), true));
            continue;
        }
        let beside = pipes_beside(host, level, Pipe::Item, *pos);
        let Some(&(_, side)) = beside.first() else { continue };
        let Some(from) = level.capability(host, &ITEMS, *pos, Some(side)) else { continue };
        let starts: Vec<[i32; 3]> = beside.iter().map(|&(q, _)| q).collect();
        let pulled: HashSet<[i32; 3]> = marks.iter().filter(|(d, _)| d == dimension).map(|&(_, q)| q).collect();
        let ends: Vec<_> = network(host, level, Pipe::Item, &starts).into_iter().filter(|(q, _)| !pulled.contains(q)).collect();
        let mut left = ITEM_RATE;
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
        let ends = network(host, level, pipe, &[click.pos]);
        let pulled = with_marks(host, |m| (ends.iter().filter(|(q, _)| m.has(pipe, &dimension, *q)).count(), false)).unwrap_or(0);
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
    for pipe in kinds {
        let now = with_marks(host, |m| (m.toggle(pipe, &dimension, click.pos), true)).unwrap_or(false);
        said.push(format!("{} {} {name}", pipe.name(), if now { "now pull from" } else { "no longer pull from" }));
    }
    say(host, said.join("; "));
    Some(())
}

#[cfg(test)]
mod tests {
    use super::*;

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
