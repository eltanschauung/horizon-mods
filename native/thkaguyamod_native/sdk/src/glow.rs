//! Wriggle glows where it is dark: real light, as a torch's, so nothing that needs the dark comes up
//! in it. A block of its own ([`BLOCK`], made after the game's light block: nobody sees or feels it)
//! goes with her through the air. It is dim, and each bug of hers that shines makes it brighter.
//!
//! The game ticks that block at random. One without her, left by a crash or a world closed on her,
//! takes itself away then.

use std::collections::HashMap;
use std::sync::{LazyLock, Mutex};

use mod_api::{BlockPart, BlockUpdateFlags, Flow, HostBlockStates, LevelRef, LevelWriteHost, LightLayer, RandomTickEvent, ServerHost};

pub const BLOCK: &str = "thkaguyamod:wriggle_glow";
/// Less light than this about her, and she glows.
const DARK: i32 = 3;
/// How bright she is alone, and at most.
const ALONE: u8 = 5;
const MOST: u8 = 14;
/// Light needs some ticks to settle after a change; so long, at most, she goes without looking.
const SETTLE: u64 = 10;
const LOOK: u64 = 60;
/// How far from her glow she looks for other light.
const FAR: i32 = 7;

#[derive(Clone, Debug, PartialEq)]
struct Glow {
    dimension: String,
    /// The block, if it is dark enough for one.
    at: Option<([i32; 3], u8)>,
    changed: u64,
    looked: u64,
}

static GLOWS: LazyLock<Mutex<HashMap<u128, Glow>>> = LazyLock::new(Default::default);

/// One who glows: who, where, in what dimension, and how bright.
pub struct Shines {
    pub uuid: u128,
    pub at: [f64; 3],
    pub dimension: String,
    pub level: u8,
}

/// How bright she is with so many bugs that shine.
pub fn brightness(shining: usize) -> u8 {
    ALONE.saturating_add(shining.min(255) as u8).min(MOST)
}

/// The strongest light that is not her own, as it is where her glow is. `light` reads block light at
/// an offset from it. Her own light falls by one a step; what is brighter than that is not hers, and
/// where it is darker something is in the way.
fn others(own: i32, light: impl Fn([i32; 3]) -> i32) -> i32 {
    let mut most = 0;
    for x in -1..=1i32 {
        for y in -1..=1i32 {
            for z in -1..=1i32 {
                let step = x.abs() + y.abs() + z.abs();
                if step == 0 {
                    continue;
                }
                for n in 1..=FAR / step {
                    let far = n * step;
                    let (here, hers) = (light([x * n, y * n, z * n]), (own - far).max(0));
                    if here < hers {
                        break;
                    }
                    if here > hers {
                        most = most.max(here - far);
                    }
                }
            }
        }
    }
    most.max(light([0; 3]) - own)
}

/// Whether it is dark there: little block light, and no daylight.
fn dark(block: i32, sky: i32, night: bool) -> bool {
    block < DARK && (if night { sky - 11 } else { sky }) < DARK + 2
}

fn ours(host: &mut dyn ServerHost, level: LevelRef, at: [i32; 3]) -> bool {
    level.block(host, at).map(|b| b.id(host)).as_deref() == Some(BLOCK)
}

fn put(host: &mut dyn ServerHost, level: LevelRef, at: [i32; 3], light: u8) -> bool {
    let Some(state) = host.block_key(BLOCK).and_then(|key| host.block_state_default(key)) else { return false };
    let states = host.block_states();
    let Ok(state) = state.with(&states, "level", &light.to_string()) else { return false };
    level.set_block(host, at, state, BlockUpdateFlags::CLIENTS).is_ok()
}

fn take(host: &mut dyn ServerHost, dimension: &str, at: [i32; 3]) {
    if let Some(level) = host.level(dimension)
        && ours(host, level, at)
    {
        level.remove_block(host, at, false);
    }
}

/// Each server tick, with all who glow now.
pub fn tick(host: &mut dyn ServerHost, now: u64, all: &[Shines]) {
    let gone: Vec<Glow> = {
        let Ok(mut g) = GLOWS.lock() else { return };
        let ids: Vec<u128> = g.keys().filter(|id| !all.iter().any(|s| s.uuid == **id)).copied().collect();
        ids.into_iter().filter_map(|id| g.remove(&id)).collect()
    };
    for g in gone {
        if let Some((at, _)) = g.at {
            take(host, &g.dimension, at);
        }
    }
    for s in all {
        let was = GLOWS.lock().ok().and_then(|g| g.get(&s.uuid).cloned());
        let new = Glow { dimension: s.dimension.clone(), at: None, changed: 0, looked: 0 };
        let is = follow(host, now, s, was.clone().unwrap_or(new));
        if was.as_ref() != Some(&is)
            && let Ok(mut g) = GLOWS.lock()
        {
            g.insert(s.uuid, is);
        }
    }
}

/// Moves, lights or puts out the glow of `s`: how it is afterwards.
fn follow(host: &mut dyn ServerHost, now: u64, s: &Shines, mut g: Glow) -> Glow {
    if g.dimension != s.dimension {
        if let Some((at, _)) = g.at {
            take(host, &g.dimension, at);
        }
        return Glow { dimension: s.dimension.clone(), at: None, changed: now, looked: now };
    }
    let Some(level) = host.level(&s.dimension) else { return g };
    let feet = [s.at[0].floor() as i32, (s.at[1] + 0.1).floor() as i32, s.at[2].floor() as i32];
    let due = now >= g.looked + LOOK;
    // It has to stand still for a moment before what is light and dark can be told.
    if now >= g.changed + SETTLE && (due || now % SETTLE == 0) {
        let night = level.day_time(host).is_some_and(|t| t.rem_euclid(24000) >= 13000);
        let (at, own) = g.at.map_or(([feet[0], feet[1] + 1, feet[2]], 0), |(at, own)| (at, i32::from(own)));
        let read = |layer, at| level.brightness(&*host, layer, at).unwrap_or(0);
        let block = |by: [i32; 3]| read(LightLayer::Block, [at[0] + by[0], at[1] + by[1], at[2] + by[2]]);
        let light = if own == 0 { block([0; 3]) } else { others(own, block) };
        let is_dark = dark(light, read(LightLayer::Sky, at), night);
        g.looked = now;
        if !is_dark {
            if let Some((at, _)) = g.at.take() {
                take(host, &g.dimension, at);
                g.changed = now;
            }
            return g;
        }
        if g.at.is_none() {
            return light_up(host, now, level, feet, s.level, g);
        }
    }
    let Some((at, own)) = g.at else { return g };
    let away = (0..3).map(|i| (at[i] - feet[i] - i32::from(i == 1)).abs()).max().unwrap_or(0);
    // On the move for long: it waits here till she has looked.
    if (away >= 2 && !(due && now < g.looked + LOOK + 2 * SETTLE)) || own != s.level || (now % 20 == 0 && !ours(host, level, at)) {
        return light_up(host, now, level, feet, s.level, g);
    }
    g
}

/// The glow at her head or her feet, wherever there is air, and gone from where it was.
fn light_up(host: &mut dyn ServerHost, now: u64, level: LevelRef, feet: [i32; 3], light: u8, mut g: Glow) -> Glow {
    let was = g.at;
    let place = [1, 0, 2].into_iter().map(|up| [feet[0], feet[1] + up, feet[2]]).find(|at| {
        matches!(level.block(host, *at).map(|b| b.id(host)).as_deref(), Some("minecraft:air" | "minecraft:cave_air" | BLOCK))
    });
    let Some(at) = place.filter(|at| put(host, level, *at, light)) else { return g };
    if let Some((old, _)) = was
        && old != at
    {
        take(host, &g.dimension, old);
    }
    g.at = Some((at, light));
    g.changed = now;
    g
}

pub fn forget() {
    if let Ok(mut g) = GLOWS.lock() {
        g.clear();
    }
}

/// On every glow: the game ticks it at random, and one that is no one's goes.
pub struct Fades;

#[mod_api::horizon_part]
impl BlockPart for Fades {
    fn random_tick(&self, level: &mut dyn LevelWriteHost, event: &mut RandomTickEvent) -> Flow {
        let at = [event.pos.x, event.pos.y, event.pos.z];
        let kept = GLOWS.lock().is_ok_and(|g| g.values().any(|g| g.at.is_some_and(|(a, _)| a == at)));
        if !kept {
            level.remove_block(at, false);
        }
        Flow::Cancel
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn far(a: [i32; 3], b: [i32; 3]) -> i32 {
        (0..3).map(|i| (a[i] - b[i]).abs()).sum()
    }

    #[test]
    fn she_is_dim_and_her_fireflies_help() {
        assert_eq!((brightness(0), brightness(3), brightness(24)), (5, 8, 14));
        assert!(dark(2, 0, false) && !dark(3, 0, false));
        // Under the open sky by night, but not by day.
        assert!(dark(0, 15, true) && !dark(0, 15, false));
    }

    #[test]
    fn her_own_light_does_not_put_her_out() {
        for own in 5..=14 {
            assert_eq!(others(own, |at| (own - far(at, [0; 3])).max(0)), 0);
            // A torch, wherever it is: what she sees of it is what it gives there.
            for torch in [[6, 0, 0], [0, 2, 9], [11, 0, 0], [4, 1, -4]] {
                let gives = 14 - far(torch, [0; 3]);
                let seen = others(own, |at| (own - far(at, [0; 3])).max(14 - far(at, torch)).max(0));
                assert!(seen <= gives && (seen >= DARK) == (gives >= DARK), "{own} {torch:?} {seen} {gives}");
            }
            // Behind a wall there may be any light.
            assert_eq!(others(own, |at| if at[0] == 2 { 0 } else if at[0] > 2 { 14 } else { (own - far(at, [0; 3])).max(0) }), 0, "{own}");
        }
    }
}
