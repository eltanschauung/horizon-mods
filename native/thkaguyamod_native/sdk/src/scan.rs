//! Satori's open 3rd Eye. Use sends out one orb of danmaku; where it strikes, be it a thing or a
//! wall, a scan runs out, and enemies, chests and ores about there are boxed through walls for a
//! while on her own screen. The server says where and which enemies ([`PAYLOAD`]); the client looks
//! through the blocks itself, one shell of a growing cube a tick.

use std::collections::HashMap;
use std::sync::{LazyLock, Mutex};
use std::time::Duration;

use mod_api::{ClientHost, ServerHost, Text, WorldDepth, WorldDrawContext, WorldLine};

use crate::items::{color, cooled, sound};
use crate::sdk::{Caster, SpellHost};
use crate::shot::{Shot, form, shot_full};
use crate::vec::{V3, v3};

pub const PAYLOAD: &str = "thkaguyamod_native:eye_scan";

const DAMAGE: f32 = 8.0;
const LEVELS: f32 = 0.06;
const REST: Duration = Duration::from_millis(1500);
/// Ticks an orb flies at most: one gone sooner struck something.
const LIFE: i32 = 60;
/// How far the scan reaches for chests and enemies, and for ores.
pub const REACH: i32 = 24;
pub const ORE_REACH: i32 = 16;
/// Ticks what it found stays boxed.
const SHOWN: u32 = 10 * 20;
const ENEMIES: usize = 64;
const BLOCKS: usize = 200;

// ---- The server's side ----

struct Orb {
    owner: u32,
    dimension: String,
    at: V3,
    seen: u64,
    flown: i32,
}

#[derive(Default)]
struct State {
    now: u64,
    out: HashMap<u32, Orb>,
}

static STATE: LazyLock<Mutex<State>> = LazyLock::new(Default::default);

pub fn forget() {
    if let Ok(mut s) = STATE.lock() {
        *s = State::default();
    }
}

/// The use key.
pub fn shoot(host: &mut dyn ServerHost, p: &Caster, from: V3, look: V3) {
    if !cooled(p.uuid, "eye_orb", REST) {
        return;
    }
    if p.game_mode != 1 {
        if !crate::gun::pay(host, p, LEVELS) {
            if cooled(p.uuid, "eye_xp", Duration::from_secs(2)) {
                host.action_bar(p.uuid, Text::literal("Needs experience or VEXP"));
            }
            return;
        }
        crate::seiga::hunger(host, p, 1);
    }
    let me = p.entity_id as u32;
    let ids = crate::fire_now(&p.dimension, me, |f| {
        f.shot(from, look, 0.0, 0.9, 1.4, 0.05, V3::ZERO, shot_full(form::BIG_LIGHT, color::RED, 0.6, DAMAGE, 0, LIFE, 0));
    });
    if let Ok(mut s) = STATE.lock() {
        let seen = s.now;
        for id in ids {
            s.out.insert(id, Orb { owner: me, dimension: p.dimension.clone(), at: from, seen, flown: 0 });
        }
    }
    sound(host, p, "minecraft:block.beacon.power_select", 1.8);
}

/// Before the shots of a level move: where each orb is.
pub fn watch(shots: &[Shot]) {
    let Ok(mut s) = STATE.lock() else { return };
    if s.out.is_empty() {
        return;
    }
    let State { now, out } = &mut *s;
    for shot in shots {
        if let Some(o) = out.get_mut(&shot.id) {
            // Where it is by the end of this tick, unless it strikes on the way.
            (o.at, o.seen, o.flown) = (shot.pos, *now, shot.count);
        }
    }
}

/// Whether what is `kind` is an enemy to show: no player, nobody's doll, no animal or villager.
pub(crate) fn enemy(kind: &str) -> bool {
    kind != "minecraft:player" && kind != "minecraft:armor_stand" && !kind.starts_with("alice_dolls:") && !crate::passive(kind)
}

/// Each server tick: an orb that struck sends its scan out.
pub fn tick(host: &mut dyn ServerHost) {
    let gone: Vec<Orb> = {
        let Ok(mut s) = STATE.lock() else { return };
        s.now += 1;
        let now = s.now;
        s.out.extract_if(|_, o| now > o.seen + 2).map(|(_, o)| o).collect()
    };
    for o in gone.into_iter().filter(|o| o.flown < LIFE - 2) {
        let Some(p) = host.casters().into_iter().find(|p| p.entity_id as u32 == o.owner && p.dimension == o.dimension) else { continue };
        let mut near: Vec<(f64, u32)> = crate::bodies(host, &o.dimension)
            .into_iter()
            .filter(|(_, kind, _)| enemy(kind))
            .map(|(id, _, b)| (((V3::from_array(b[0]) + V3::from_array(b[1])) * 0.5 - o.at).length(), id))
            .filter(|(far, _)| *far <= f64::from(REACH))
            .collect();
        near.sort_by(|a, b| a.0.total_cmp(&b.0));
        near.truncate(ENEMIES);
        let ids: Vec<u32> = near.into_iter().map(|n| n.1).collect();
        if let Some(player) = host.player(p.uuid) {
            let _ = player.send_payload(host, &mod_api::PayloadId(PAYLOAD.into()), mod_api::PayloadBytes(told(o.at, &ids)));
        }
        if let Some(l) = host.level(&o.dimension) {
            l.play_sound(host, "minecraft:block.beacon.activate", o.at.array(), mod_api::SoundSource::Players, 0.8, 1.8);
        }
    }
}

fn told(at: V3, ids: &[u32]) -> Vec<u8> {
    at.array().iter().flat_map(|v| v.to_le_bytes()).chain(ids.iter().flat_map(|i| i.to_le_bytes())).collect()
}

fn heard(bytes: &[u8]) -> Option<(V3, Vec<u32>)> {
    let (at, ids) = bytes.split_at_checked(24)?;
    if ids.len() % 4 != 0 || ids.len() > ENEMIES * 4 {
        return None;
    }
    let mut n = at.chunks_exact(8).map(|c| f64::from_le_bytes(c.try_into().unwrap_or_default()));
    let at = v3(n.next()?, n.next()?, n.next()?);
    (at.length().is_finite()).then(|| (at, ids.chunks_exact(4).map(|c| u32::from_le_bytes(c.try_into().unwrap_or_default())).collect()))
}

// ---- The client's side ----

struct Scan {
    at: V3,
    enemies: Vec<u32>,
    blocks: Vec<([i32; 3], u32)>,
    age: u32,
}

static SCANS: Mutex<Vec<Scan>> = Mutex::new(Vec::new());

pub fn receive(bytes: &[u8]) {
    let (Some((at, enemies)), Ok(mut s)) = (heard(bytes), SCANS.lock()) else { return };
    // A few at once are plenty.
    if s.len() >= 3 {
        s.remove(0);
    }
    s.push(Scan { at, enemies, blocks: Vec::new(), age: 0 });
}

pub fn clear() {
    if let Ok(mut s) = SCANS.lock() {
        s.clear();
    }
}

/// The blocks just `r` out from `c`, on the faces of a cube.
fn shell(c: [i32; 3], r: i32) -> impl Iterator<Item = [i32; 3]> {
    (-r..=r).flat_map(move |x| {
        (-r..=r).flat_map(move |y| {
            // Inside, only its two ends.
            let step = if x.abs() == r || y.abs() == r { 1 } else { (2 * r).max(1) as usize };
            (-r..=r).step_by(step).map(move |z| [c[0] + x, c[1] + y, c[2] + z])
        })
    })
}

/// What colour a block is boxed in, if the scan shows it at all.
fn colour(id: &str, ores: bool) -> Option<u32> {
    let path = id.rsplit(':').next().unwrap_or(id);
    if path.ends_with("chest") || path == "barrel" || path.ends_with("shulker_box") {
        return Some(0xFFFF_C030);
    }
    if !ores {
        return None;
    }
    if path == "ancient_debris" {
        return Some(0xFF8A_4A3A);
    }
    if !(path.ends_with("_ore") || path.contains("_ore_")) {
        return None;
    }
    let by = [
        ("diamond", 0xFF40_F0F0),
        ("emerald", 0xFF30_E050),
        ("gold", 0xFFFF_E040),
        ("iron", 0xFFE0_B090),
        ("copper", 0xFFE0_7030),
        ("redstone", 0xFFFF_2020),
        ("lapis", 0xFF30_50FF),
        ("coal", 0xFF50_5050),
        ("quartz", 0xFFF0_F0F0),
    ];
    Some(by.iter().find(|(k, _)| path.contains(k)).map_or(0xFFE0_40E0, |(_, c)| *c))
}

pub fn client_tick(host: &dyn ClientHost) {
    let Ok(mut scans) = SCANS.lock() else { return };
    if scans.is_empty() {
        return;
    }
    let level = host.local_player().and_then(|p| p.entity().level(host));
    for s in scans.iter_mut() {
        let r = s.age as i32;
        s.age += 1;
        let Some(level) = level.filter(|_| r <= REACH) else { continue };
        for pos in shell(s.at.array().map(|v| v.floor() as i32), r) {
            if s.blocks.len() >= BLOCKS {
                break;
            }
            if let Some(c) = level.block(host, pos).and_then(|b| colour(&b.id(host), r <= ORE_REACH)) {
                s.blocks.push((pos, c));
            }
        }
    }
    scans.retain(|s| s.age < SHOWN);
}

fn cube(lines: &mut Vec<WorldLine>, lo: [f64; 3], hi: [f64; 3], colour: u32) {
    let corner = |i: usize| [0, 1, 2].map(|a| if i >> a & 1 == 1 { hi[a] } else { lo[a] });
    for from in 0..8usize {
        for axis in (0..3).filter(|a| from >> a & 1 == 0) {
            lines.push(WorldLine::new(corner(from), corner(from | 1 << axis), colour, 1.5, WorldDepth::ThroughWalls));
        }
    }
}

/// The scan's edge as it runs out: three rings about where the orb struck.
fn rings(lines: &mut Vec<WorldLine>, at: V3, r: f64) {
    const PARTS: u32 = 40;
    let point = |axis: usize, i: u32| {
        let (sin, cos) = (f64::from(i) / f64::from(PARTS) * std::f64::consts::TAU).sin_cos();
        let d = match axis {
            0 => v3(cos, 0.0, sin),
            1 => v3(cos, sin, 0.0),
            _ => v3(0.0, cos, sin),
        };
        (at + d * r).array()
    };
    for axis in 0..3 {
        lines.extend((0..PARTS).map(|i| WorldLine::new(point(axis, i), point(axis, i + 1), 0xFFFF_4060, 2.0, WorldDepth::ThroughWalls)));
    }
}

pub fn draw(host: &dyn ClientHost, out: &mut dyn WorldDrawContext, partial: f32) {
    let Ok(scans) = SCANS.lock() else { return };
    if scans.is_empty() {
        return;
    }
    let level = host.local_player().and_then(|p| p.entity().level(host));
    let mut lines = Vec::new();
    for s in scans.iter() {
        let r = f64::from(s.age) + f64::from(partial);
        if r < f64::from(REACH) {
            rings(&mut lines, s.at, r);
        }
        for (pos, colour) in &s.blocks {
            let lo = pos.map(|v| f64::from(v) + 0.02);
            cube(&mut lines, lo, lo.map(|v| v + 0.96), *colour);
        }
        let Some(level) = level.filter(|_| !s.enemies.is_empty()) else { continue };
        // They may have walked on since.
        let far = f64::from(REACH) * 2.0;
        let near = level.entities_in(host, s.at.array().map(|v| v - far), s.at.array().map(|v| v + far)).unwrap_or_default();
        for e in near.into_iter().filter(|e| s.enemies.contains(&e.id())) {
            if let Some(b) = e.bounding_box(host)
                && ((V3::from_array(b[0]) + V3::from_array(b[1])) * 0.5 - s.at).length() <= r
            {
                cube(&mut lines, b[0], b[1], 0xFFFF_4040);
            }
        }
    }
    let _ = out.lines(&lines);
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn the_shells_look_at_every_block_once() {
        let mut seen = HashSet::new();
        for r in 0..=5 {
            for pos in shell([3, -2, 7], r) {
                assert!(seen.insert(pos), "{pos:?} twice");
            }
        }
        assert_eq!(seen.len(), 11 * 11 * 11);
    }

    #[test]
    fn what_was_struck_reaches_the_client() {
        let at = v3(1.5, -60.25, 9.0);
        assert_eq!(heard(&told(at, &[4, 77])).map(|h| (h.0.array(), h.1)), Some((at.array(), vec![4, 77])));
        assert!(heard(&[0; 10]).is_none() && heard(&[0; 27]).is_none());
        assert!(heard(&told(v3(f64::NAN, 0.0, 0.0), &[])).is_none());
    }

    #[test]
    fn it_shows_enemies_chests_and_ores() {
        assert!(enemy("minecraft:zombie") && enemy("thmobs:cirno") && enemy("arcadiandream:red_fairy"));
        assert!(!enemy("minecraft:cow") && !enemy("minecraft:villager") && !enemy("minecraft:player") && !enemy("alice_dolls:shanghai"));
        assert!(colour("minecraft:trapped_chest", false).is_some() && colour("minecraft:barrel", false).is_some());
        assert!(colour("minecraft:deepslate_diamond_ore", true).is_some() && colour("minecraft:deepslate_diamond_ore", false).is_none());
        assert!(colour("minecraft:stone", true).is_none());
        assert!(crate::sdk::ITEMS.contains(&"thkaguyamod:third_eye"));
    }
}
