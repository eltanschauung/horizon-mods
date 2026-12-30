//! Block faces' settings, after Mekanism's side configuration, and the Universal Controller.
//!
//! Sneak and right-click any block's face with the Kappa Wrench: its face menu (`face_screen`).
//!
//! - Normal: pipes join as usual. No pipes: no pipe joins this face. Auto-empty: the item and
//!   energy pipes there pull out of it, as a pulling end does. Fill: pipes there put into it.
//! - Takes: Items, Gases, Liquids, Power. A pipe of a kind the face doesn't take won't join it
//!   (network cables count as items; the universal pipe joins if the face takes anything).
//! - Set items, up to nine: what a universal pipe fills this face with, and the only things an
//!   Auto-empty face sends (none set: anything).
//!
//! The Universal Controller has two ports, which have no face menu. The dark gold one on its back
//! takes network cables, both ways: the Kappa Servers (racks) they reach are its store, cell racks
//! for power and drive racks for items, and a terminal on them sees all the controller does. The
//! gold one on its top takes energy pipes, in only: power from the racks, cells and generators on
//! them. Universal pipes join its other four faces, and a universal network with no controller or
//! connector on it moves nothing. With one:
//!
//! - Power: every face on the network that takes it is fed from the racks, 6,400 FE a tick each;
//!   turn Power off in a face's menu and it gets none. An Auto-empty face (a generator) is drained
//!   into the racks instead.
//! - Items: the pipe never pulls them. A terminal on it shows the racks' items as its own, and a
//!   face's menu lists them to send: a click sends a stack into that face, a right-click one. A
//!   Fill face is sent its set items on its own, each half second.
//! - Liquids, each half second: from Auto-empty faces to the other faces that take liquids.
//!
//! The Universal Connector, red, is a controller's far end: it has no store of its own but that of
//! the controllers a Faith Shrine joins it to (`shrine_net`), and feeds its red faces the same way.
//! The gold port on its top gives power out to the energy pipes or block there; the orange one on
//! its back is for tanks, which are yet to come. Controllers a shrine joins share their stores too.
//!
//! The settings, and the controllers known, are kept in `<world>/kappa_tech/faces.tsv`.

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::{LazyLock, Mutex};

use mod_api::{Direction, FLUIDS, Hand, HostTransaction, ITEMS, ItemPlace, LevelRef, ServerHost, move_resources};

use crate::face_screen::{Act, MAX_SET, View};
use crate::pipes::{self, Pipe, SIDES};

pub const UNIVERSAL: &str = "kappa_tech:kappa_universal_pipe";
pub const CONTROLLER: &str = "kappa_tech:kappa_universal_controller";
pub const CONNECTOR: &str = "kappa_tech:kappa_universal_connector";

/// A controller's or connector's port.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Port {
    /// A controller's back: network cables.
    Network,
    /// A controller's top: energy pipes, into it.
    PowerIn,
    /// A connector's top: energy pipes, out of it.
    PowerOut,
    /// A connector's back: tanks, some day.
    Tanks,
}

impl Port {
    fn line(self) -> &'static str {
        match self {
            Self::Network => "Network port: Network Cables only, both ways",
            Self::PowerIn => "Power port: energy pipes only, into the controller",
            Self::PowerOut => "Power port: energy pipes only, out of the connector",
            Self::Tanks => "Tank port: nothing joins it yet",
        }
    }
}

pub fn is_head(block: &str) -> bool {
    block == CONTROLLER || block == CONNECTOR
}

/// The port on `side` of a `block` that faces `facing`.
pub fn port_of(block: &str, facing: &str, side: Direction) -> Option<Port> {
    let (top, back) = match block {
        CONTROLLER => (Port::PowerIn, Port::Network),
        CONNECTOR => (Port::PowerOut, Port::Tanks),
        _ => return None,
    };
    if side == Direction::Up {
        Some(top)
    } else if side == back_of(facing) {
        Some(back)
    } else {
        None
    }
}

/// Whether a pipe of `pipe` joins a controller or connector where it has `port`.
pub fn port_joins(port: Option<Port>, pipe: Pipe) -> bool {
    match port {
        Some(Port::Network) => pipe == Pipe::Cable,
        Some(Port::PowerIn | Port::PowerOut) => pipe == Pipe::Energy,
        Some(Port::Tanks) => false,
        None => pipe == Pipe::Universal,
    }
}

pub const NORMAL: u8 = 0;
pub const NO_PIPES: u8 = 1;
pub const AUTO_EMPTY: u8 = 2;
pub const FILL: u8 = 3;

pub const TAKES_ITEMS: u8 = 1;
pub const TAKES_GASES: u8 = 2;
pub const TAKES_LIQUIDS: u8 = 4;
pub const TAKES_POWER: u8 = 8;
pub const TAKES_ALL: u8 = 15;

/// What each face on a universal network is fed a tick.
pub const POWER_RATE: u32 = pipes::ENERGY_RATE;
/// How many items each face moves each half second.
pub const ITEM_RATE: u32 = pipes::ITEM_RATE;
/// How much liquid each Auto-empty face sends each half second, in mB.
pub const LIQUID_RATE: u32 = 1_000;
/// The most controllers kept.
const MAX_CONTROLLERS: usize = 256;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Face {
    pub mode: u8,
    pub takes: u8,
    pub items: Vec<String>,
}

impl Default for Face {
    fn default() -> Self {
        Self { mode: NORMAL, takes: TAKES_ALL, items: Vec::new() }
    }
}

impl Face {
    fn is_default(&self) -> bool {
        *self == Self::default()
    }

    /// Whether a pipe of `pipe` may join this face.
    pub fn lets(&self, pipe: Pipe) -> bool {
        self.mode != NO_PIPES && self.takes & bit(pipe) != 0
    }

    /// Whether an Auto-empty face sends `item`.
    pub fn sends(&self, item: &str) -> bool {
        self.items.is_empty() || self.items.iter().any(|i| i == item)
    }
}

/// The kinds a pipe carries, as the face menu's buttons.
pub fn bit(pipe: Pipe) -> u8 {
    match pipe {
        Pipe::Item | Pipe::Cable => TAKES_ITEMS,
        Pipe::Gas => TAKES_GASES,
        Pipe::Energy => TAKES_POWER,
        Pipe::Universal => TAKES_ALL,
    }
}

type Key = (String, [i32; 3], usize);

#[derive(Default, Debug, PartialEq)]
pub struct Faces {
    pub set: HashMap<Key, Face>,
    pub controllers: HashSet<[i32; 3]>,
}

impl Faces {
    pub fn get(&self, dimension: &str, pos: [i32; 3], face: usize) -> Face {
        if self.set.is_empty() {
            return Face::default();
        }
        self.set.get(&(dimension.to_owned(), pos, face)).cloned().unwrap_or_default()
    }

    pub fn put(&mut self, dimension: &str, pos: [i32; 3], face: usize, f: Face) {
        let key = (dimension.to_owned(), pos, face);
        if f.is_default() {
            self.set.remove(&key);
        } else {
            self.set.insert(key, f);
        }
    }

    /// A line a face (`F dimension x y z face mode takes items,…`) and a line a controller (`C x y z`).
    pub fn encode(&self) -> String {
        let mut lines: Vec<String> = self
            .set
            .iter()
            .map(|((d, p, i), f)| format!("F\t{d}\t{}\t{}\t{}\t{i}\t{}\t{}\t{}", p[0], p[1], p[2], f.mode, f.takes, f.items.join(",")))
            .collect();
        lines.extend(self.controllers.iter().map(|p| format!("C\t{}\t{}\t{}", p[0], p[1], p[2])));
        lines.sort_unstable();
        lines.join("\n")
    }

    pub fn decode(text: &str) -> Self {
        let mut out = Self::default();
        for line in text.lines() {
            let f: Vec<&str> = line.split('\t').collect();
            let n = |s: &str| s.parse::<i32>().ok();
            match f.as_slice() {
                ["F", d, x, y, z, i, mode, takes, items] => {
                    let (Some(x), Some(y), Some(z), Ok(i), Ok(mode), Ok(takes)) = (n(x), n(y), n(z), i.parse::<usize>(), mode.parse::<u8>(), takes.parse::<u8>())
                    else {
                        continue;
                    };
                    if i >= 6 || mode > FILL {
                        continue;
                    }
                    let items = items.split(',').filter(|s| !s.is_empty()).take(MAX_SET).map(str::to_owned).collect();
                    out.put(d, [x, y, z], i, Face { mode, takes: takes & TAKES_ALL, items });
                }
                ["C", x, y, z] => {
                    if let (Some(x), Some(y), Some(z)) = (n(x), n(y), n(z)) {
                        out.controllers.insert([x, y, z]);
                    }
                }
                _ => {}
            }
        }
        out
    }
}

static FACES: LazyLock<Mutex<Option<(PathBuf, Faces)>>> = LazyLock::new(Default::default);

/// Runs `f` on the open world's face settings, loading them first; saved when `f` says so.
fn with_faces<R>(host: &dyn ServerHost, f: impl FnOnce(&mut Faces) -> (R, bool)) -> Option<R> {
    let path = host.world_dir()?.join(crate::machines::NS).join("faces.tsv");
    let mut guard = FACES.lock().ok()?;
    if guard.as_ref().is_none_or(|(p, _)| *p != path) {
        let text = std::fs::read_to_string(&path).unwrap_or_default();
        *guard = Some((path.clone(), Faces::decode(&text)));
    }
    let (_, faces) = guard.as_mut()?;
    let (result, save) = f(faces);
    if save {
        crate::write(&path, &faces.encode());
    }
    Some(result)
}

pub fn face_at(host: &dyn ServerHost, dimension: &str, pos: [i32; 3], face: usize) -> Face {
    with_faces(host, |f| (f.get(dimension, pos, face), false)).unwrap_or_default()
}

/// Whether a pipe of `pipe` may join the face `face` of the block at `pos`.
pub fn lets_join(host: &dyn ServerHost, dimension: &str, pos: [i32; 3], face: usize, pipe: Pipe) -> bool {
    face_at(host, dimension, pos, face).lets(pipe)
}

/// The pipe ends of `pipe` at Auto-empty faces: their dimension, the pipe's place and its side.
pub fn emptying(host: &dyn ServerHost, pipe: Pipe) -> Vec<(String, [i32; 3], usize)> {
    if !matches!(pipe, Pipe::Item | Pipe::Energy) {
        return Vec::new();
    }
    with_faces(host, |f| {
        let found = f
            .set
            .iter()
            .filter(|(_, face)| face.mode == AUTO_EMPTY && face.takes & bit(pipe) != 0)
            .map(|((d, p, i), _)| {
                let o = SIDES[*i].0;
                (d.clone(), [p[0] + o[0], p[1] + o[1], p[2] + o[2]], pipes::across(*i))
            })
            .collect();
        (found, false)
    })
    .unwrap_or_default()
}

pub fn note_controller(host: &dyn ServerHost, pos: [i32; 3]) {
    with_faces(host, |f| {
        if f.controllers.contains(&pos) || f.controllers.len() >= MAX_CONTROLLERS {
            return ((), false);
        }
        f.controllers.insert(pos);
        ((), true)
    });
}

pub fn is_rack(block: &str) -> bool {
    block == crate::server::SERVER || block == crate::server::UPPER
}

fn back_of(facing: &str) -> Direction {
    match facing {
        "south" => Direction::North,
        "west" => Direction::East,
        "east" => Direction::West,
        _ => Direction::South,
    }
}

/// The port on `side` of the controller or connector `block` at `pos`.
pub fn port(host: &dyn ServerHost, level: LevelRef, pos: [i32; 3], block: &str, side: Direction) -> Option<Port> {
    let facing = level.block_property(host, pos, "facing").unwrap_or_else(|| "north".to_owned());
    port_of(block, &facing, side)
}

fn add(a: [i32; 3], b: [i32; 3]) -> [i32; 3] {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

fn index_of(side: Direction) -> usize {
    SIDES.iter().position(|(_, d)| *d == side).unwrap_or(0)
}

// ---- The controller ----

type End = ([i32; 3], Direction);

/// The blocks on `port` of the controller or connector `block` at `pos`: the one against it, or
/// those its pipes there reach.
fn on_port(host: &dyn ServerHost, level: LevelRef, pos: [i32; 3], block: &str, wanted: Port, pipe: Pipe) -> Vec<End> {
    let Some(&(d, side)) = SIDES.iter().find(|(_, side)| port(host, level, pos, block, *side) == Some(wanted)) else { return Vec::new() };
    let q = add(pos, d);
    match crate::block_at(host, level, q) {
        Some(b) if b == pipe.block() => {
            if pipes::pipes_beside(host, level, pipe, pos).iter().any(|(p, _)| *p == q) {
                pipes::network(host, level, pipe, &[q])
            } else {
                Vec::new()
            }
        }
        Some(b) if Pipe::of_block(&b).is_none() => vec![(q, pipes::opposite(side))],
        _ => Vec::new(),
    }
}

/// What a controller or connector works with: its racks, and all that gives it power.
#[derive(Clone, Default)]
struct Store {
    racks: Vec<End>,
    power: Vec<End>,
}

impl Store {
    fn add(&mut self, other: Self) {
        for (list, more) in [(&mut self.racks, other.racks), (&mut self.power, other.power)] {
            for e in more {
                if !list.iter().any(|(q, _)| *q == e.0) {
                    list.push(e);
                }
            }
        }
    }
}

/// The store on the ports of the controller at `pos` itself: each rack once. A connector has none.
fn own_store(host: &dyn ServerHost, level: LevelRef, pos: [i32; 3]) -> Store {
    let mut out = Store::default();
    if !crate::is_loaded_at(host, level, pos) || crate::block_at(host, level, pos).as_deref() != Some(CONTROLLER) {
        return out;
    }
    let mut seen = HashSet::new();
    let mut rack = |q: [i32; 3], side: Direction, block: &str| {
        let key = crate::server::key_of(host, level, q, block)?;
        seen.insert(key).then_some((key, side))
    };
    for (q, side) in on_port(host, level, pos, CONTROLLER, Port::Network, Pipe::Cable) {
        let Some(block) = crate::block_at(host, level, q) else { continue };
        if is_rack(&block) {
            out.racks.extend(rack(q, side, &block));
        }
    }
    out.power.clone_from(&out.racks);
    for (q, side) in on_port(host, level, pos, CONTROLLER, Port::PowerIn, Pipe::Energy) {
        let Some(block) = crate::block_at(host, level, q) else { continue };
        if is_rack(&block) {
            out.power.extend(rack(q, side, &block));
        } else if crate::cell::tier(&block).is_some() || pipes::is_generator(&block) {
            out.power.push((q, side));
        }
    }
    out
}

/// Each controller's and connector's store, kept for half a second: it is asked every tick.
type StoreKey = (String, [i32; 3]);
static STORES: LazyLock<Mutex<(u64, HashMap<StoreKey, Store>)>> = LazyLock::new(Default::default);

/// What the controller or connector at `pos` works with: its own store, and those of the
/// controllers Faith Shrines join it to.
fn store(host: &dyn ServerHost, level: LevelRef, pos: [i32; 3]) -> Store {
    let now = crate::ticks() / 10;
    let key = (level.dimension_id().to_owned(), pos);
    if let Ok(mut s) = STORES.lock() {
        if s.0 != now {
            *s = (now, HashMap::new());
        }
        if let Some(found) = s.1.get(&key) {
            return found.clone();
        }
    }
    let mut out = own_store(host, level, pos);
    for other in crate::shrine_net::shared(&key.0, pos) {
        out.add(own_store(host, level, other));
    }
    if let Ok(mut s) = STORES.lock() {
        s.1.insert(key, out.clone());
    }
    out
}

/// Where the racks and power of the controller at `pos` itself stand.
pub fn sources_of(host: &dyn ServerHost, level: LevelRef, pos: [i32; 3]) -> Vec<[i32; 3]> {
    own_store(host, level, pos).power.into_iter().map(|(q, _)| q).collect()
}

/// The controllers and connectors known that stand in `level` now.
fn heads(host: &dyn ServerHost, level: LevelRef) -> Vec<([i32; 3], String)> {
    let known: Vec<[i32; 3]> = with_faces(host, |f| (f.controllers.iter().copied().collect(), false)).unwrap_or_default();
    known
        .into_iter()
        .filter(|c| crate::is_loaded_at(host, level, *c))
        .filter_map(|c| Some((c, crate::block_at(host, level, c).filter(|b| is_head(b))?)))
        .collect()
}

/// The controllers and connectors within `reach` blocks of `pos`, nearest first.
pub fn heads_near(host: &dyn ServerHost, level: LevelRef, pos: [i32; 3], reach: i32) -> Vec<([i32; 3], String)> {
    let far = |c: &[i32; 3]| (0..3).map(|i| (c[i] - pos[i]).abs()).max().unwrap_or(0);
    let mut near: Vec<_> = heads(host, level).into_iter().filter(|(c, _)| far(c) <= reach).collect();
    near.sort_by_key(|(c, _)| (far(c), *c));
    near
}

/// The racks of every controller and connector whose universal pipes, or whose network port's
/// cables, reach the block at `pos`.
pub fn racks_reaching(host: &dyn ServerHost, level: LevelRef, pos: [i32; 3]) -> Vec<End> {
    let mut out = Store::default();
    for (c, block) in heads(host, level) {
        let cabled = |ends: Vec<End>| ends.iter().any(|(q, _)| *q == pos);
        if cabled(fed(host, level, c)) || cabled(on_port(host, level, c, &block, Port::Network, Pipe::Cable)) {
            out.add(store(host, level, c));
        }
    }
    out.racks
}

/// The blocks on the networks of every controller whose universal pipes reach the block at `pos`.
pub fn machines_reaching(host: &dyn ServerHost, level: LevelRef, pos: [i32; 3]) -> Vec<([i32; 3], String)> {
    let mut out: Vec<([i32; 3], String)> = Vec::new();
    for (c, _) in heads(host, level) {
        let ends = fed(host, level, c);
        if !ends.iter().any(|(q, _)| *q == pos) {
            continue;
        }
        for (q, _) in ends {
            if q != pos
                && !out.iter().any(|(o, _)| *o == q)
                && let Some(block) = crate::block_at(host, level, q)
            {
                out.push((q, block));
            }
        }
    }
    out.sort();
    out
}

/// The most kinds a face menu lists.
pub const MAX_LISTED: usize = 135;

/// What the racks hold: each item once, most first.
fn stored(host: &mut dyn ServerHost, level: LevelRef, racks: &[([i32; 3], Direction)]) -> Vec<(String, u64)> {
    let mut counts: HashMap<String, u64> = HashMap::new();
    for &(q, side) in racks {
        let Some(c) = level.capability(host, &ITEMS, q, Some(side)) else { continue };
        for index in 0..c.size(host) {
            let Some(resource) = c.resource(host, index) else { continue };
            let n = u64::from(c.amount(host, index));
            if n > 0 {
                *counts.entry(resource.item().id(host)).or_default() += n;
            }
        }
    }
    let mut list: Vec<(String, u64)> = counts.into_iter().collect();
    list.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    list.truncate(MAX_LISTED);
    list
}

/// Sends `item` from the racks reaching the block into its face: a stack, or one.
fn send(host: &mut dyn ServerHost, (dimension, pos, face): &Key, item: &str, one: bool) {
    let Some(level) = host.level(dimension) else { return };
    let racks = racks_reaching(host, level, *pos);
    let end = (*pos, SIDES[(*face).min(5)].1);
    let mut left: u32 = if one { 1 } else { 64 };
    for (rq, rside) in racks {
        let Some(from) = level.capability(host, &ITEMS, rq, Some(rside)) else { continue };
        for index in 0..from.size(host) {
            if left == 0 {
                return;
            }
            let Some(resource) = from.resource(host, index) else { continue };
            if resource.item().id(host) != item {
                continue;
            }
            left -= pipes::send_item(host, level, dimension, &from, index, &resource, end, left).min(left);
        }
    }
}

/// The faces a controller at `pos` feeds: the ends of the universal pipes on its other faces.
fn fed(host: &dyn ServerHost, level: LevelRef, pos: [i32; 3]) -> Vec<([i32; 3], Direction)> {
    let block = crate::block_at(host, level, pos).unwrap_or_default();
    let starts: Vec<[i32; 3]> = pipes::pipes_beside(host, level, Pipe::Universal, pos)
        .into_iter()
        .filter(|&(_, side)| port(host, level, pos, &block, side).is_none())
        .map(|(q, _)| q)
        .collect();
    if starts.is_empty() {
        return Vec::new();
    }
    pipes::network(host, level, Pipe::Universal, &starts)
        .into_iter()
        .filter(|(q, _)| *q != pos && crate::block_at(host, level, *q).is_some_and(|b| !is_head(&b) && !is_rack(&b)))
        .collect()
}

/// Each tick: the controllers feed their networks (power each tick, items and liquids each half second).
pub fn tick(host: &mut dyn ServerHost, tick: u64) {
    let controllers: Vec<[i32; 3]> = with_faces(host, |f| (f.controllers.iter().copied().collect(), false)).unwrap_or_default();
    if controllers.is_empty() {
        return;
    }
    let mut gone = Vec::new();
    for pos in controllers {
        let mut here = false;
        for level in crate::levels_played(host) {
            if !crate::is_loaded_at(host, level, pos) {
                here = true;
                continue;
            }
            let Some(block) = crate::block_at(host, level, pos).filter(|b| is_head(b)) else { continue };
            here = true;
            feed(host, level, pos, tick);
            if block == CONNECTOR {
                give_out(host, level, pos);
            }
        }
        if !here {
            gone.push(pos);
        }
    }
    if !gone.is_empty() {
        with_faces(host, |f| {
            gone.iter().for_each(|p| {
                f.controllers.remove(p);
            });
            ((), true)
        });
    }
}

fn feed(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], tick: u64) {
    let ends = fed(host, level, pos);
    if ends.is_empty() {
        return;
    }
    let dimension = level.dimension_id().to_owned();
    let Store { racks, power } = store(host, level, pos);
    let faces: Vec<Face> = ends.iter().map(|&(q, side)| face_at(host, &dimension, q, index_of(side))).collect();
    if !power.is_empty() {
        for (&end, face) in ends.iter().zip(&faces) {
            if face.takes & TAKES_POWER == 0 {
                continue;
            }
            let mut left = POWER_RATE;
            for &rack in &power {
                if left == 0 {
                    break;
                }
                let (from, to) = if face.mode == AUTO_EMPTY { (end, rack) } else { (rack, end) };
                left -= pipes::move_at(host, level, &dimension, from, to, left).min(left);
            }
        }
    }
    if tick % 10 != 0 {
        return;
    }
    if !racks.is_empty() {
        for (&end, face) in ends.iter().zip(&faces) {
            if face.takes & TAKES_ITEMS == 0 {
                continue;
            }
            if face.mode == FILL && !face.items.is_empty() {
                fill(host, level, &dimension, &racks, end, face);
            }
        }
    }
    let from: Vec<([i32; 3], Direction)> =
        ends.iter().zip(&faces).filter(|(_, f)| f.mode == AUTO_EMPTY && f.takes & TAKES_LIQUIDS != 0).map(|(e, _)| *e).collect();
    let to: Vec<([i32; 3], Direction)> =
        ends.iter().zip(&faces).filter(|(_, f)| f.mode != AUTO_EMPTY && f.takes & TAKES_LIQUIDS != 0).map(|(e, _)| *e).collect();
    for (fq, fside) in from {
        let Some(a) = level.capability(host, &FLUIDS, fq, Some(fside)) else { continue };
        let mut left = LIQUID_RATE;
        for &(tq, tside) in &to {
            if left == 0 {
                break;
            }
            let Some(b) = level.capability(host, &FLUIDS, tq, Some(tside)) else { continue };
            let moved = host.transaction(|host, tx| move_resources(host, &a, &b, |_| true, left, tx)).unwrap_or(0);
            left -= moved.min(left);
        }
    }
}

/// A connector's power port: power out to the energy blocks on it, as fast as a face is fed.
fn give_out(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3]) {
    let power = store(host, level, pos).power;
    if power.is_empty() {
        return;
    }
    let dimension = level.dimension_id().to_owned();
    for (q, side) in on_port(host, level, pos, CONNECTOR, Port::PowerOut, Pipe::Energy) {
        let Some(block) = crate::block_at(host, level, q) else { continue };
        let key = crate::server::key_of(host, level, q, &block).unwrap_or(q);
        if is_head(&block) || pipes::is_generator(&block) || power.iter().any(|(p, _)| *p == q || *p == key) {
            continue;
        }
        let mut left = POWER_RATE;
        for &from in &power {
            if left == 0 {
                break;
            }
            left -= pipes::move_at(host, level, &dimension, from, (q, side), left).min(left);
        }
    }
}

/// A Fill face given its set items out of the racks.
fn fill(host: &mut dyn ServerHost, level: LevelRef, dimension: &str, racks: &[([i32; 3], Direction)], end: ([i32; 3], Direction), face: &Face) {
    let mut left = ITEM_RATE;
    for &(rq, rside) in racks {
        let Some(from) = level.capability(host, &ITEMS, rq, Some(rside)) else { continue };
        for index in 0..from.size(host) {
            if left == 0 {
                return;
            }
            let Some(resource) = from.resource(host, index) else { continue };
            let id = resource.item().id(host);
            if !face.items.iter().any(|i| *i == id) {
                continue;
            }
            left -= pipes::send_item(host, level, dimension, &from, index, &resource, end, left).min(left);
        }
    }
}

// ---- The face menu, on the server ----

/// Each open face menu: its player's dimension, block and face.
static OPEN: LazyLock<Mutex<HashMap<u128, Key>>> = LazyLock::new(Default::default);
static ACTS: LazyLock<Mutex<Vec<(u128, Act)>>> = LazyLock::new(Default::default);

/// What the player holds to add: the offhand's item, or the main hand's when it isn't the wrench.
fn held(host: &mut dyn ServerHost, player: u128) -> String {
    for hand in [Hand::Off, Hand::Main] {
        if let Some(stack) = (ItemPlace::PlayerHand { player, hand }).stack(host) {
            let id = stack.item().id(host);
            if !crate::machines::is_wrench(&id) {
                return id;
            }
        }
    }
    String::new()
}

fn send_view(host: &mut dyn ServerHost, player: u128, (dimension, pos, face): &Key) -> bool {
    let Some(level) = host.level(dimension) else { return false };
    let Some(block) = crate::block_at(host, level, *pos) else { return false };
    if block == "minecraft:air" {
        return false;
    }
    let f = face_at(host, dimension, *pos, *face);
    let racks = racks_reaching(host, level, *pos);
    let network = if racks.is_empty() { Vec::new() } else { stored(host, level, &racks) };
    let view = View {
        title: pipes::title(&block),
        face: *face as u8,
        mode: f.mode,
        takes: f.takes,
        items: f.items,
        held: held(host, player),
        linked: !racks.is_empty(),
        network,
    };
    let Some(p) = host.player(player) else { return false };
    p.send_payload(host, &mod_api::PayloadId(crate::face_screen::VIEW_PAYLOAD.into()), mod_api::PayloadBytes(crate::face_screen::encode_view(&view)))
        .is_ok()
}

/// Opens the face menu of the face `normal` of the block at `pos`.
pub fn open(host: &mut dyn ServerHost, player: u128, dimension: &str, pos: [i32; 3], normal: [i32; 3], block: &str) {
    let face = SIDES.iter().position(|(d, _)| *d == normal).unwrap_or(0);
    if is_head(block) {
        note_controller(host, pos);
        // A port does one thing: it has no settings.
        let found = host.level(dimension).and_then(|level| port(host, level, pos, block, SIDES[face].1));
        if let Some(found) = found {
            crate::action_bar(host, player, found.line().to_owned());
            return;
        }
    }
    let key = (dimension.to_owned(), pos, face);
    if send_view(host, player, &key)
        && let Ok(mut open) = OPEN.lock()
    {
        open.insert(player, key);
    }
}

/// From a client: a click in its face menu, done on the next tick.
pub fn receive_act(player: u128, bytes: &[u8]) {
    if let Some(a) = crate::face_screen::decode_act(bytes)
        && let Ok(mut acts) = ACTS.lock()
        && acts.len() < 256
    {
        acts.push((player, a));
    }
}

/// The face's settings after a click.
pub fn apply(mut f: Face, act: Act, held: &str) -> Face {
    match act {
        Act::Mode(m) if m <= FILL => f.mode = m,
        Act::Toggle(b) => f.takes ^= b & TAKES_ALL,
        Act::AddHeld if !held.is_empty() && f.items.len() < MAX_SET && !f.items.iter().any(|i| i == held) => f.items.push(held.to_owned()),
        Act::Remove(i) if usize::from(i) < f.items.len() => {
            f.items.remove(usize::from(i));
        }
        _ => {}
    }
    f
}

/// Each tick: the face menus' clicks; every half second the open ones are shown again.
pub fn act_tick(host: &mut dyn ServerHost, tick: u64) {
    let acts: Vec<(u128, Act)> = ACTS.lock().map(|mut a| std::mem::take(&mut *a)).unwrap_or_default();
    for (me, act) in acts {
        let Some(key) = OPEN.lock().ok().and_then(|o| o.get(&me).cloned()) else { continue };
        if act == Act::Closed {
            if let Ok(mut o) = OPEN.lock() {
                o.remove(&me);
            }
            continue;
        }
        if let Act::Send(item, one) = &act {
            send(host, &key, item, *one);
            send_view(host, me, &key);
            continue;
        }
        let hand = held(host, me);
        let (dimension, pos, face) = key.clone();
        with_faces(host, |f| {
            let now = apply(f.get(&dimension, pos, face), act.clone(), &hand);
            f.put(&dimension, pos, face, now);
            ((), true)
        });
        pipes::face_changed(pos);
        send_view(host, me, &key);
    }
    if tick % 10 == 0 {
        let open: Vec<(u128, Key)> = OPEN.lock().map(|o| o.iter().map(|(p, k)| (*p, k.clone())).collect()).unwrap_or_default();
        for (me, key) in open {
            if !send_view(host, me, &key)
                && let Ok(mut o) = OPEN.lock()
            {
                o.remove(&me);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const OW: &str = "minecraft:overworld";

    #[test]
    fn settings_are_kept_and_plain_faces_are_not_written() {
        let mut f = Faces::default();
        f.put(OW, [1, 2, 3], 4, Face { mode: AUTO_EMPTY, takes: TAKES_ITEMS | TAKES_POWER, items: vec!["minecraft:coal".into()] });
        f.put(OW, [5, 6, 7], 0, Face::default());
        f.controllers.insert([9, 9, 9]);
        let back = Faces::decode(&f.encode());
        assert_eq!(back, f);
        assert_eq!(back.set.len(), 1);
        assert_eq!(back.get(OW, [5, 6, 7], 0), Face::default());
    }

    #[test]
    fn a_face_lets_only_the_pipes_it_takes() {
        let items_only = Face { mode: NORMAL, takes: TAKES_ITEMS, items: vec![] };
        assert!(items_only.lets(Pipe::Item) && items_only.lets(Pipe::Cable) && items_only.lets(Pipe::Universal));
        assert!(!items_only.lets(Pipe::Energy) && !items_only.lets(Pipe::Gas));
        let none = Face { mode: NO_PIPES, ..Face::default() };
        assert!(!none.lets(Pipe::Item) && !none.lets(Pipe::Universal));
        let nothing = Face { takes: 0, ..Face::default() };
        assert!(!nothing.lets(Pipe::Universal));
    }

    #[test]
    fn clicks_change_the_face() {
        let f = apply(Face::default(), Act::Mode(FILL), "");
        assert_eq!(f.mode, FILL);
        let f = apply(f, Act::Toggle(TAKES_POWER), "");
        assert_eq!(f.takes, TAKES_ALL ^ TAKES_POWER);
        let f = apply(f, Act::AddHeld, "minecraft:iron_ore");
        let f = apply(f, Act::AddHeld, "minecraft:iron_ore");
        assert_eq!(f.items, vec!["minecraft:iron_ore".to_owned()]);
        let f = apply(f, Act::Remove(0), "");
        assert!(f.items.is_empty());
        let mut f = Face::default();
        for i in 0..12 {
            f = apply(f, Act::AddHeld, &format!("m:i{i}"));
        }
        assert_eq!(f.items.len(), MAX_SET);
        assert!(Face::default().sends("anything"));
        assert!(!f.sends("m:i11") && f.sends("m:i0"));
    }

    #[test]
    fn each_port_takes_its_own_pipe_and_the_other_faces_the_universal_one() {
        let all = [Pipe::Energy, Pipe::Item, Pipe::Gas, Pipe::Cable, Pipe::Universal];
        let joins = |block: &str, side| -> Vec<Pipe> { all.into_iter().filter(|p| port_joins(port_of(block, "north", side), *p)).collect() };
        assert_eq!(joins(CONTROLLER, Direction::Up), [Pipe::Energy]);
        assert_eq!(joins(CONTROLLER, Direction::South), [Pipe::Cable]);
        assert_eq!(joins(CONNECTOR, Direction::Up), [Pipe::Energy]);
        assert_eq!(joins(CONNECTOR, Direction::South), []);
        for block in [CONTROLLER, CONNECTOR] {
            for side in [Direction::North, Direction::East, Direction::West, Direction::Down] {
                assert_eq!(joins(block, side), [Pipe::Universal]);
            }
        }
        assert_eq!(port_of("minecraft:stone", "north", Direction::Up), None);
    }

    #[test]
    fn the_controllers_back_is_opposite_its_front() {
        assert_eq!(back_of("north"), Direction::South);
        assert_eq!(back_of("south"), Direction::North);
        assert_eq!(back_of("east"), Direction::West);
        assert_eq!(back_of("west"), Direction::East);
    }
}
