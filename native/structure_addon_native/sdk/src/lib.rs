//! The Structure Add-on's command: `/structure clear` takes away the generated building you look at,
//! whichever mod or the game itself made it, and puts back the ground the world had there.
//!
//! The game says which positions a structure's pieces hold and what its generator makes of a column
//! before anything is built on it. The building is walked out from the block looked at, then cleared
//! a chunk a tick, so a whole walled city goes without a stutter.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::{LazyLock, Mutex};
use std::time::{Duration, Instant};

use mod_api::text::Text;
use mod_api::{
    BlockEdit, BlockRun, BlockState, ClipBlock, ClipFluid, CommandSource, Flow, Hooks, HostSide,
    LevelRef, Registrar, RegistrationContext, ServerHost,
};

/// How far she may stand from the building, in blocks; nearer when the world isn't loaded so far.
const REACH: [f64; 3] = [160.0, 80.0, 32.0];
/// The largest building, in cells of 2 x 2 x 2 blocks.
const LARGEST: usize = 600_000;
/// How long the walk may take of one tick.
const SLICE: Duration = Duration::from_millis(8);
const AIR: &str = "minecraft:air";
const WATER: &str = "minecraft:water";

type Cell = [i32; 3];

/// Which of a cell's eight blocks a piece holds, a bit for each.
type Mask = u8;

/// A building being walked out, then cleared.
struct Job {
    player: u128,
    level: LevelRef,
    structure: String,
    /// Cells to look at, and all those met.
    next: Vec<Cell>,
    met: HashSet<Cell>,
    held: HashMap<Cell, Mask>,
    /// Once walked: each chunk's columns, and the heights of each the building holds.
    chunks: Option<Vec<Chunk>>,
    /// Part of it is where the world isn't loaded.
    cut: bool,
    changed: u64,
}

type Chunk = BTreeMap<(i32, i32), Vec<i32>>;

static JOBS: LazyLock<Mutex<Vec<Job>>> = LazyLock::new(Default::default);

fn cell_of(pos: [i32; 3]) -> Cell {
    pos.map(|v| v.div_euclid(2))
}

fn blocks_of(cell: Cell) -> [[i32; 3]; 8] {
    std::array::from_fn(|i| std::array::from_fn(|a| cell[a] * 2 + (i as i32 >> a & 1)))
}

fn neighbours(c: Cell) -> [Cell; 6] {
    let [x, y, z] = c;
    [[x + 1, y, z], [x - 1, y, z], [x, y + 1, z], [x, y - 1, z], [x, y, z + 1], [x, y, z - 1]]
}

/// Which blocks of `cell` are held. Opposite corners both held stand for all eight.
fn mask(cell: Cell, mut held: impl FnMut([i32; 3]) -> bool) -> Mask {
    let blocks = blocks_of(cell);
    let (first, last) = (held(blocks[0]), held(blocks[7]));
    if first && last {
        return 0xFF;
    }
    let mut m = u8::from(first) | u8::from(last) << 7;
    for (i, b) in blocks.iter().enumerate().take(7).skip(1) {
        m |= u8::from(held(*b)) << i;
    }
    m
}

/// The cells found, as columns by chunk, each with the heights it holds in order.
fn by_chunk(held: &HashMap<Cell, Mask>) -> Vec<Chunk> {
    let mut chunks: BTreeMap<(i32, i32), Chunk> = BTreeMap::new();
    for (cell, m) in held {
        for (i, [x, y, z]) in blocks_of(*cell).into_iter().enumerate() {
            if m >> i & 1 == 1 {
                chunks.entry((x >> 4, z >> 4)).or_default().entry((x, z)).or_default().push(y);
            }
        }
    }
    let mut chunks: Vec<Chunk> = chunks.into_values().collect();
    for heights in chunks.iter_mut().flat_map(|c| c.values_mut()) {
        heights.sort_unstable();
    }
    chunks
}

/// What the ground had at height `y` of a column whose highest block is `top`, one below `height`.
fn ground(y: i32, height: i32, top: &str, water: Option<i32>) -> &str {
    let deep = height - 1 - y;
    let sandstone = match top {
        "minecraft:red_sand" => "minecraft:red_sandstone",
        _ => "minecraft:sandstone",
    };
    let clay = top.ends_with("terracotta");
    match deep {
        i32::MIN..=-1 if water.is_some_and(|w| y < w) => WATER,
        i32::MIN..=-1 => AIR,
        0 => top,
        1..=3 if matches!(top, "minecraft:grass_block" | "minecraft:podzol" | "minecraft:mycelium") => "minecraft:dirt",
        1..=3 => top,
        4..=6 if matches!(top, "minecraft:sand" | "minecraft:red_sand") => sandstone,
        4..=14 if clay => "minecraft:terracotta",
        _ if y < 0 => "minecraft:deepslate",
        _ => "minecraft:stone",
    }
}

/// `heights` of one column as runs of one block each: (lowest, how many, block).
fn runs<'a>(heights: &[i32], block: impl Fn(i32) -> &'a str) -> Vec<(i32, u32, &'a str)> {
    let mut out: Vec<(i32, u32, &str)> = Vec::new();
    for &y in heights {
        let b = block(y);
        match out.last_mut() {
            Some((from, n, was)) if *from + *n as i32 == y && *was == b => *n += 1,
            _ => out.push((y, 1, b)),
        }
    }
    out
}

/// `mod:some_big_tower` as "Some Big Tower".
fn named(id: &str) -> String {
    let path = id.rsplit([':', '/']).next().unwrap_or(id);
    path.split('_')
        .filter(|w| !w.is_empty())
        .map(|w| {
            let mut c = w.chars();
            c.next().map(|f| f.to_uppercase().collect::<String>() + c.as_str()).unwrap_or_default()
        })
        .collect::<Vec<_>>()
        .join(" ")
}

fn tell(host: &mut dyn ServerHost, player: u128, text: String) {
    if let Some(p) = host.player(player) {
        let _ = p.tell(host, Text::literal(text));
    }
}

/// The structure one of whose pieces holds `pos`; `Err` where the world can't say.
fn piece_at(host: &dyn ServerHost, level: LevelRef, pos: [i32; 3]) -> Result<Option<String>, ()> {
    let found = level.structures_at(host, pos).ok_or(())?;
    Ok(found.into_iter().find(|s| s.in_piece).map(|s| s.structure))
}

fn start(host: &mut dyn ServerHost, player: u128) -> Result<String, &'static str> {
    if JOBS.lock().is_ok_and(|j| j.iter().any(|j| j.player == player)) {
        return Err("Still clearing the last one");
    }
    let me = host.player(player).map(|p| p.entity()).ok_or("No player")?;
    let (level, eye, [yaw, pitch]) = (|| Some((me.level(host)?, me.eye_position(host)?, me.rotation(host)?)))().ok_or("No player")?;
    let (yaw, pitch) = (f64::from(yaw).to_radians(), f64::from(pitch).to_radians());
    let way = [-yaw.sin() * pitch.cos(), -pitch.sin(), yaw.cos() * pitch.cos()];
    let hit = REACH
        .iter()
        .find_map(|r| {
            let to = std::array::from_fn(|a| eye[a] + way[a] * r);
            level.clip(host, eye, to, ClipBlock::Outline, ClipFluid::None)
        })
        .filter(|h| !h.miss && !h.world_border)
        .ok_or("Look at a building first")?;
    let structure = piece_at(host, level, hit.block)
        .map_err(|()| "This world can't say what was built there")?
        .ok_or("That block isn't part of a generated building")?;
    let name = named(&structure);
    let from = cell_of(hit.block);
    if let Ok(mut jobs) = JOBS.lock() {
        jobs.push(Job {
            player,
            level,
            structure,
            next: vec![from],
            met: HashSet::from([from]),
            held: HashMap::new(),
            chunks: None,
            cut: false,
            changed: 0,
        });
    }
    Ok(name)
}

/// Walks the building on for a slice of the tick. `Err` when it is too large.
fn walk(host: &dyn ServerHost, job: &mut Job) -> Result<(), ()> {
    let began = Instant::now();
    while let Some(cell) = job.next.pop() {
        let mut cut = false;
        let m = mask(cell, |pos| match job.level.structures_at(host, pos) {
            Some(all) => all.iter().any(|s| s.in_piece && s.structure == job.structure),
            None => {
                cut = true;
                false
            }
        });
        job.cut |= cut;
        if m != 0 {
            job.held.insert(cell, m);
            if job.held.len() > LARGEST {
                return Err(());
            }
            for n in neighbours(cell) {
                if job.met.insert(n) {
                    job.next.push(n);
                }
            }
        }
        if began.elapsed() > SLICE {
            return Ok(());
        }
    }
    job.chunks = Some(by_chunk(&job.held));
    (job.met, job.held) = Default::default();
    Ok(())
}

/// Puts one chunk's ground back. The blocks changed, or why not.
fn clear(host: &mut dyn ServerHost, level: LevelRef, chunk: &Chunk) -> Result<u64, String> {
    let dimension = level.dimension_id();
    let columns: Vec<(i32, i32)> = chunk.keys().copied().collect();
    let terrain = host.terrain_surface(dimension, &columns)?;
    let mut edit = BlockEdit::default();
    let mut palette: HashMap<String, u32> = HashMap::new();
    for ((&(x, z), heights), column) in chunk.iter().zip(&terrain) {
        // A column with no ground of its own (the End's void) is only emptied.
        let (height, top, water) = column.as_ref().map_or((i32::MIN + 1, AIR, None), |c| (c.height, c.block.as_str(), c.water));
        for (y, n, block) in runs(heights, |y| if height == i32::MIN + 1 { AIR } else { ground(y, height, top, water) }) {
            let index = match palette.get(block) {
                Some(i) => *i,
                None => {
                    let state: BlockState = host.block_state_id(block).ok_or_else(|| format!("no {block}"))?;
                    edit.palette.push(state);
                    let i = edit.palette.len() as u32 - 1;
                    palette.insert(block.to_owned(), i);
                    i
                }
            };
            edit.runs.push(BlockRun { x, z, y, height: n, surface: None, block: index, only: None });
        }
    }
    host.edit_blocks(dimension, &edit)
}

fn tick(host: &mut dyn ServerHost, level: LevelRef) {
    let Some(mut job) = JOBS.lock().ok().and_then(|mut j| {
        let i = j.iter().position(|j| j.level == level)?;
        Some(j.remove(i))
    }) else {
        return;
    };
    let name = named(&job.structure);
    let done = match &mut job.chunks {
        None => match walk(host, &mut job) {
            Ok(()) => None,
            Err(()) => Some(format!("{name} is too large to clear")),
        },
        Some(chunks) => match chunks.pop().map(|c| clear(host, level, &c)) {
            Some(Ok(n)) => {
                job.changed += n;
                None
            }
            Some(Err(why)) => Some(format!("Could not clear {name}: {why}")),
            None if job.cut => Some(format!("Cleared the loaded part of {name} ({} blocks). Go nearer to the rest and run it again", job.changed)),
            None => Some(format!("Cleared {name} ({} blocks)", job.changed)),
        },
    };
    match done {
        Some(text) => tell(host, job.player, text),
        None => {
            if let Ok(mut jobs) = JOBS.lock() {
                jobs.push(job);
            }
        }
    }
}

#[derive(Default)]
struct Mod;

#[mod_api::horizon_mod]
impl Hooks for Mod {
    fn register(&self, _: &mut dyn Registrar, _: &RegistrationContext) {}

    fn register_commands(&self, _: &mut dyn ServerHost, event: &mut mod_api::RegisterCommandsEvent<'_>) {
        event.commands.push(mod_api::Command::op("structure clear", 2));
    }

    fn run_mod_command(&self, host: &mut dyn ServerHost, event: &mut mod_api::RunModCommandEvent<'_>) -> Flow {
        let path: Vec<&str> = event.command.literals.iter().map(|l| l.trim_start_matches('/')).collect();
        if path != ["structure", "clear"] {
            return Flow::Continue;
        }
        if let CommandSource::Player { player, .. } = event.source {
            let id = player.uuid();
            let text = match start(host, id) {
                Ok(name) => format!("Clearing {name}..."),
                Err(why) => why.to_owned(),
            };
            tell(host, id, text);
        }
        Flow::Cancel
    }

    fn level_tick_post(&self, host: HostSide<'_>, event: &mut mod_api::LevelTickPostEvent) {
        if let HostSide::Server(host) = host {
            tick(host, event.level);
        }
    }

    fn server_stopped(&self, _: &mut dyn ServerHost, _: &mut mod_api::ServerStoppedEvent) {
        if let Ok(mut jobs) = JOBS.lock() {
            jobs.clear();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_cell_knows_its_blocks_below_zero_too() {
        assert_eq!(cell_of([-1, 3, 4]), [-1, 1, 2]);
        assert!(blocks_of([-1, 1, 2]).contains(&[-1, 3, 4]));
    }

    #[test]
    fn a_box_with_odd_edges_is_held_to_the_block() {
        let inside = |[x, y, z]: [i32; 3]| (1..=5).contains(&x) && (-3..=2).contains(&y) && z == 7;
        let (mut next, mut held) = (vec![cell_of([3, 0, 7])], HashMap::new());
        while let Some(c) = next.pop() {
            let m = mask(c, inside);
            if m != 0 && held.insert(c, m).is_none() {
                next.extend(neighbours(c).into_iter().filter(|n| !held.contains_key(n)));
            }
        }
        let columns: Vec<_> = by_chunk(&held).into_iter().flatten().collect();
        assert_eq!(columns.iter().map(|(at, _)| *at).collect::<Vec<_>>(), (1..=5).map(|x| (x, 7)).collect::<Vec<_>>());
        assert!(columns.iter().all(|(_, ys)| *ys == (-3..=2).collect::<Vec<_>>()));
    }

    #[test]
    fn the_ground_comes_back_as_it_was() {
        let grass = |y| ground(y, 64, "minecraft:grass_block", None);
        assert_eq!([grass(70), grass(63), grass(61), grass(40), grass(-5)], [AIR, "minecraft:grass_block", "minecraft:dirt", "minecraft:stone", "minecraft:deepslate"]);
        assert_eq!(ground(58, 63, "minecraft:red_sand", None), "minecraft:red_sandstone");
        assert_eq!(ground(55, 63, "minecraft:orange_terracotta", None), "minecraft:terracotta");
        assert_eq!([ground(60, 50, "minecraft:sand", Some(63)), ground(63, 50, "minecraft:sand", Some(63))], [WATER, AIR]);
    }

    #[test]
    fn a_column_is_few_runs() {
        let r = runs(&[60, 61, 62, 63, 64, 65, 80], |y| ground(y, 64, "minecraft:sand", None));
        assert_eq!(r, [(60, 4, "minecraft:sand"), (64, 2, AIR), (80, 1, AIR)]);
    }

    #[test]
    fn a_name_to_read() {
        assert_eq!(named("generatormods:tower_dungeon_wizards"), "Tower Dungeon Wizards");
    }
}
