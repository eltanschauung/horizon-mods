use super::Game;
use horizon_client::containers::BlockEntity;
use horizon_core::nbt::{JavaString, Tag};
use horizon_core::random::RandomSource;
use horizon_world::level::flags;
use std::{cell::RefCell, collections::HashMap, path::PathBuf};
type Pos = (i32, i32, i32);
const BOX: &str = "lunatic:donation_box";
const POINT: &str = "arcadiandream:point_item";
const PORTAL: &str = "minecraft:nether_portal";
const KEY: &str = "gensokyo_portal:timer";
const MINUTE: i64 = 1200;
const DIRECTIONS: [(i32, i32); 4] = [(0, 1), (-1, 0), (0, -1), (1, 0)];
// Coordinates relative to the box. Each row runs left to right facing the gate.
const ROWS: [(i32, &str); 7] = [
    (0, "C   C"),
    (1, "L   L"),
    (2, "L   L"),
    (3, "L   L"),
    (4, "SPSSSPS"),
    (5, "<PSGSP>"),
    (6, "TUVBBBBBWXT"),
];
fn at(p: Pos, d: usize, x: i32, y: i32) -> Pos {
    let (dx, dz) = DIRECTIONS[d];
    (p.0 + 2 * dx + x * dz, p.1 + y, p.2 + 2 * dz - x * dx)
}
fn name<'a>(g: &'a Game<'_>, p: Pos) -> &'a str {
    g.pack
        .assets
        .registry
        .state(g.world.block(p.0, p.1, p.2))
        .map_or("", |s| s.name.as_str())
}
fn matches_frame(g: &Game<'_>, p: Pos, d: usize, active: bool) -> bool {
    let right = ["east", "south", "west", "north"];
    for (y, row) in ROWS {
        for (i, c) in row.bytes().enumerate() {
            let q = at(p, d, i as i32 - row.len() as i32 / 2, y);
            let (id, props): (&str, &[(&str, &str)]) = match c {
                b' ' => {
                    let n = name(g, q);
                    if !(matches!(
                        n,
                        "minecraft:air" | "minecraft:cave_air" | "minecraft:void_air"
                    ) || active && n == PORTAL)
                    {
                        return false;
                    }
                    continue;
                }
                b'C' => ("minecraft:cobbled_deepslate", &[]),
                b'L' => ("biomesoplenty:stripped_redwood_log", &[("axis", "y")]),
                b'S' => ("biomesoplenty:redwood_slab", &[("type", "bottom")]),
                b'P' => ("biomesoplenty:redwood_planks", &[]),
                b'G' => ("minecraft:gold_block", &[]),
                b'T' | b'B' => (
                    "minecraft:deepslate_tile_slab",
                    &[("type", if c == b'T' { "top" } else { "bottom" })],
                ),
                _ => (
                    if matches!(c, b'<' | b'>') {
                        "biomesoplenty:redwood_stairs"
                    } else {
                        "minecraft:deepslate_tile_stairs"
                    },
                    &[
                        (
                            "half",
                            if matches!(c, b'V' | b'W') {
                                "bottom"
                            } else {
                                "top"
                            },
                        ),
                        (
                            "facing",
                            right[if matches!(c, b'<' | b'U' | b'W') {
                                d
                            } else {
                                (d + 2) % 4
                            }],
                        ),
                    ],
                ),
            };
            if name(g, q) != id {
                return false;
            }
            let Some(s) = g.pack.assets.registry.state(g.world.block(q.0, q.1, q.2)) else {
                return false;
            };
            if !props
                .iter()
                .all(|(k, v)| s.properties.get(*k).is_some_and(|a| a == v))
            {
                return false;
            }
        }
    }
    true
}
type Cue = (&'static str, f32, f32, usize);
const OFFERING: Cue = ("minecraft:block.lava.extinguish", 0.6, 1.8, 0);
const OPEN: Cue = ("gensokyo_portal:portal.create", 0.6, 1.0, 4);
const CLOSE: Cue = ("minecraft:block.fire.extinguish", 0.85, 1.0, 4);

fn effect(g: &mut Game<'_>, p: Pos, (sound, volume, pitch, source): Cue) {
    let a = [p.0 as f64 + 0.5, p.1 as f64 + 1.0, p.2 as f64 + 0.5];
    if let Some(host) = g.lan.as_ref() {
        host.hub.sound(sound, a, volume, pitch, source as i32, None);
    }
    use horizon_client::particles::{ParticleOptions, ParticleType};
    g.lan_level_particles(
        &ParticleOptions::simple(ParticleType::Poof),
        a,
        [0.22, 0.08, 0.22],
        0.025,
        20,
        None,
    );
    g.audio.play_on(source, sound, Some(a), volume, pitch);
    g.death_poof(a, 0.5, 0.45);
}
fn fill(g: &mut Game<'_>, p: Pos, d: usize, on: bool) {
    let reg = &g.pack.assets.registry;
    let Some(mut id) = reg.default_state(if on { PORTAL } else { "minecraft:air" }) else {
        return;
    };
    if on {
        let mut s = reg.state(id).unwrap().clone();
        s.properties
            .insert("axis".into(), if d % 2 == 0 { "x" } else { "z" }.into());
        id = reg.resolve(&s).unwrap_or(id);
    }
    for y in 0..4 {
        for x in -1..=1 {
            let q = at(p, d, x, y);
            if (name(g, q) == PORTAL) == on {
                continue;
            }
            if let Err(error) = g.level_set_with_flags(
                [q.0, q.1, q.2],
                id,
                flags::UPDATE_CLIENTS | flags::UPDATE_KNOWN_SHAPE,
            ) {
                eprintln!("Torii update failed at {q:?}: {error}");
                return;
            }
        }
    }
}
fn loaded(g: &Game<'_>, p: Pos, d: usize) -> bool {
    [-5, 5].into_iter().all(|x| {
        let q = at(p, d, x, 0);
        g.world.loaded(q.0, q.2)
    })
}
// Timer persists in the box. Remember the footprint separately so removal
// of the entire block entity can still extinguish its portal.
type Gates = HashMap<Pos, usize>;
thread_local! {static ACTIVE:RefCell<HashMap<super::Dim,Gates>>=RefCell::default();}
pub(super) fn tick(g: &mut Game<'_>) {
    if !g.on("gensokyo_portal")
        || g.options.execution_role.is_client()
        || g.world.game_time % 5 != 0
    {
        return;
    }
    let ready = destination(g).is_some();
    let now = g.world.game_time as i64;
    // Each dimension ticks separately. An unloaded or broken gate in one
    // level must never clear portal blocks at the same position in another.
    let mut active = ACTIVE.with_borrow_mut(|levels| levels.remove(&g.dim).unwrap_or_default());
    let boxes: Vec<_> = (&g.world.block_entities)
        .into_iter()
        .filter_map(|(&p, e)| match e {
            BlockEntity::Mod(_) if name(g, p) == BOX => Some(p),
            _ => None,
        })
        .collect();
    let key = JavaString::from(KEY);
    for p in boxes {
        let Some(BlockEntity::Mod(m)) = g.world.block_entities.get(&p) else {
            continue;
        };
        let count: i32 = m
            .items
            .iter()
            .flatten()
            .filter(|s| s.item.as_ref() == POINT)
            .map(|s| s.count as i32)
            .sum();
        let prev = match m.nbt.get(&key) {
            Some(Tag::Long(n)) if *n >= 0 => Some(((*n % 4) as usize, *n / 4)),
            _ => None,
        };
        if prev.is_none() && count < 16 {
            continue;
        }
        let (d, due) = if let Some(pair) = prev {
            pair
        } else {
            let Some(d) = (0..4).find(|&d| loaded(g, p, d) && matches_frame(g, p, d, false)) else {
                continue;
            };
            (d, now + MINUTE)
        };
        if !loaded(g, p, d) {
            continue;
        }
        let valid = ready && count > 0 && matches_frame(g, p, d, true);
        // The 16-point opening requirement covers the roll, even across slots.
        let cost = if !valid {
            0
        } else if prev.is_none() {
            2 + g.world.random.next_int_bound(3).unwrap_or(0)
        } else {
            i32::from(now >= due)
        };
        let on = valid && count > cost;
        if cost > 0 || !on {
            let Some(BlockEntity::Mod(m)) = g.world.block_entities.get_mut(&p) else {
                continue;
            };
            let mut remaining = cost as u32;
            for slot in m.items.iter_mut() {
                if remaining == 0 {
                    break;
                }
                let Some(stack) = slot.as_mut().filter(|s| s.item.as_ref() == POINT) else {
                    continue;
                };
                let take = remaining.min(stack.count);
                stack.count -= take;
                remaining -= take;
                if stack.count == 0 {
                    *slot = None;
                }
            }
            if on {
                m.nbt
                    .insert(key.clone(), Tag::Long((now + MINUTE) * 4 + d as i64));
            } else {
                m.nbt.remove(&key);
            }
            g.mark_block_entity_updated(p);
            if cost > 0 {
                g.container_changed(p);
                effect(g, p, OFFERING);
            }
        }
        if on {
            active.insert(p, d);
            fill(g, p, d, true);
        } else {
            active.remove(&p);
            fill(g, p, d, false);
        }
        if on && prev.is_none() {
            effect(g, at(p, d, 0, 1), OPEN);
        } else if !on && prev.is_some() {
            effect(g, at(p, d, 0, 1), CLOSE);
        }
    }
    active.retain(|&p, d| {
        if !g.world.loaded(p.0, p.2) || !loaded(g, p, *d) || name(g, p) == BOX {
            return true;
        }
        fill(g, p, *d, false);
        effect(g, at(p, *d, 0, 1), CLOSE);
        false
    });
    if !active.is_empty() {
        ACTIVE.with_borrow_mut(|levels| {
            levels.insert(g.dim, active);
        });
    }
}

use horizon_client::save::{Level, LevelShape, SaveDir, dimension_dir};
use std::{fs, io, path::Path};
pub(super) const ID: &str = "gensokyo_portal:gensokyo";
type Spawn = [i32; 3];
// Integrated and dedicated servers each run their level ticks on one thread.
thread_local! {static MAP:RefCell<Option<(PathBuf,Spawn)>>=const{RefCell::new(None)};}
pub(super) fn destination(g: &Game<'_>) -> Option<Spawn> {
    MAP.with_borrow(|m| {
        m.as_ref()
            .filter(|(root, _)| root == &g.world_root)
            .map(|(_, spawn)| *spawn)
    })
}
pub(super) fn prepare(g: &Game<'_>) {
    MAP.set(None);
    ACTIVE.with_borrow_mut(HashMap::clear);
    if !g.on("gensokyo_portal") || g.options.execution_role.is_client() {
        return;
    }
    if super::Dim::extra(ID).is_none() {
        eprintln!("Gensokyo portal disabled: dimension registration missing");
        return;
    }
    match import(&g.world_root) {
        Ok(spawn) => {
            eprintln!("Gensokyo ready at {spawn:?}");
            MAP.set(Some((g.world_root.clone(), spawn)));
        }
        Err(err) => eprintln!("Gensokyo portal disabled for this session: {err}"),
    }
}
fn invalid(msg: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, msg.to_owned())
}
fn check(dir: &Path, spawn: Spawn) -> io::Result<Spawn> {
    let [x, y, z] = spawn;
    if !(-64..383).contains(&y) || x.unsigned_abs() >= 30_000_000 || z.unsigned_abs() >= 30_000_000
    {
        return Err(invalid("invalid Gensokyo world spawn"));
    }
    let save = SaveDir::new(dir.to_owned(), LevelShape::OVERWORLD);
    if save.raw_chunk(x >> 4, z >> 4).is_none() {
        return Err(invalid("cannot read Gensokyo spawn chunk"));
    }
    Ok(spawn)
}
fn import(root: &Path) -> io::Result<Spawn> {
    let dest = dimension_dir(root, ID);
    let marker = "gensokyo-spawn.json";
    if dest.try_exists()? {
        let spawn = serde_json::from_slice(&fs::read(dest.join(marker))?)
            .map_err(|_| invalid("invalid Gensokyo spawn marker"))?;
        return check(&dest, spawn);
    }
    let parent = root.parent().unwrap_or(Path::new("."));
    let source = [
        parent.join("Gensokyo"),
        parent.join("saves/Gensokyo"),
        PathBuf::from("saves/Gensokyo"),
    ]
    .into_iter()
    .find(|p| p.join("level.dat").is_file())
    .ok_or_else(|| invalid("place the Gensokyo save beside the host world"))?;
    if source.canonicalize()? == root.canonicalize()? {
        return Err(invalid("the host world is the Gensokyo template"));
    }
    let lock = source.join("session.lock");
    let _guard = if lock.try_exists()? {
        let f = fs::File::open(lock)?;
        f.try_lock_shared()
            .map_err(|_| invalid("close the Gensokyo template before importing"))?;
        Some(f)
    } else {
        None
    };
    let level =
        Level::read_summary(&source).ok_or_else(|| invalid("invalid Gensokyo level.dat"))?;
    if level.spawn_dimension() != "minecraft:overworld" {
        return Err(invalid("expected Gensokyo Overworld spawn"));
    }
    let spawn = level
        .world_spawn
        .ok_or_else(|| invalid("missing Gensokyo spawn"))?;
    let from = dimension_dir(&source, "minecraft:overworld");
    check(&from, spawn)?;
    fs::create_dir_all(dest.parent().unwrap())?;
    let stage = dest.with_extension(&format!("import-{}", std::process::id()));
    fs::create_dir(&stage)?;
    let result = (|| {
        // Never copy player identities, host settings, tickets or session state.
        for kind in ["region", "entities", "poi"] {
            let src = from.join(kind);
            if kind != "region" && !src.try_exists()? {
                continue;
            }
            if !src.symlink_metadata()?.is_dir() {
                return Err(invalid("invalid map directory"));
            }
            let out = stage.join(kind);
            fs::create_dir(&out)?;
            for file in fs::read_dir(src)? {
                let file = file?;
                if !matches!(
                    file.path().extension().and_then(|s| s.to_str()),
                    Some("mca" | "mcc")
                ) {
                    continue;
                }
                if !file.file_type()?.is_file() {
                    return Err(invalid("invalid map region"));
                }
                fs::copy(file.path(), out.join(file.file_name()))?;
            }
        }
        check(&stage, spawn)?;
        fs::write(stage.join(marker), serde_json::to_vec(&spawn)?)?;
        fs::rename(&stage, &dest)?;
        Ok(spawn)
    })();
    if result.is_err() {
        let _ = fs::remove_dir_all(stage);
    }
    result
}

// Recover the association from the saved timer even before the first upkeep tick.
pub(super) fn torii(g: &Game<'_>, entry: Pos) -> bool {
    if !g.on("gensokyo_portal") {
        return false;
    }
    let key = JavaString::from(KEY);
    for d in 0..4 {
        for x in -1..=1 {
            let off = at((0, 0, 0), d, x, 0);
            for y in 0..4 {
                let p = (entry.0 - off.0, entry.1 - y, entry.2 - off.2);
                if let Some(BlockEntity::Mod(m)) = g.world.block_entities.get(&p)
                    && matches!(m.nbt.get(&key),Some(Tag::Long(n)) if *n>=0 && *n%4==d as i64)
                    && name(g, p) == BOX
                {
                    return true;
                }
            }
        }
    }
    false
}
