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
thread_local! {static ACTIVE:RefCell<(PathBuf,HashMap<Pos,usize>)>=RefCell::default();}
pub(super) fn tick(g: &mut Game<'_>) {
    if !g.on("gensokyo_portal") || g.dim.id() != "minecraft:overworld" || g.world.game_time % 5 != 0
    {
        return;
    }
    let now = g.world.game_time as i64;
    let mut active = ACTIVE.with_borrow_mut(|(root, map)| {
        if root != &g.world_root {
            *root = g.world_root.clone();
            map.clear()
        }
        std::mem::take(map)
    });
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
        let valid = count > 0 && matches_frame(g, p, d, true);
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
    ACTIVE.with_borrow_mut(|s| s.1 = active);
}
