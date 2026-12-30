//! Yukari's, Ran's, Suwako's, Tenshi's, Remilia's, Flandre's, Letty's, Seija's, Nue's, Murasa's and Yuyuko's own danmaku spells (Lunatic's Magic page asks for one with its
//! tag), after spells of theirs that no spell card here has:
//! - Yukari's Barrier "Quadruple Barrier": four squares of talismans, one in another, spread from her.
//! - Ran's Shiki Radiance "Princess Tenko -Illusion-": fox fires light one after another around her,
//!   and each opens into a ring.
//! - Suwako's great stone frog, that drops in front of her (`suwako`).
//! - Tenshi's lava, that breaks out of the ground around her (`tenshi`).
//! - Remilia's Scarlet Sign "Scarlet Meister": a wide sweep of great red shots, each trailing small ones.
//! - Jo'on's "Queen of Bubble": golden bubbles spiral out all around her.
//! - Flandre's Taboo "Cranberry Trap": two rings around what she looks at close in on it.
//! - Letty's "Winter Sign": rings of ice burst out all around her, and freeze as Cirno's do.
//! - Koakuma's "Little Devil's Updraft": rings of red and purple shots, one above another as they
//!   lift her, and she floats back down.
//! - Seija's "Reverse Needle": three volleys of needles, that turn what they hit over (`seija`).
//! - Nue's "Seeds of the Unidentified": red, green and blue seeds that fool what they hit (`nue`).
//! - Murasa's "Tsunami": three walls of water, one behind another, that sweep on ahead of her.
//! - Yuyuko's "Resurrection Butterfly": rings of butterflies that open around her like petals.

use std::collections::HashMap;
use std::sync::{LazyLock, Mutex};

use mod_api::{ServerHost, Text};

use crate::items::{color, sound};
use crate::pattern::Fire;
use crate::sdk::{Caster, SpellHost};
use crate::seiga::{has_tag, hunger, pay_levels, spell_boost};
use crate::shot::{form, shot_full};
use crate::vec::{V3, angle, v3};

pub const BARRIER_TAG: &str = "thkaguyamod.yukari_fire";
pub const MEISTER_TAG: &str = "thkaguyamod.remilia_fire";
pub const QUEEN_TAG: &str = "thkaguyamod.joon_fire";
pub const TRAP_TAG: &str = "thkaguyamod.flandre_fire";
pub const WINTER_TAG: &str = "thkaguyamod.letty_fire";
pub const NEEDLE_TAG: &str = "thkaguyamod.seija_fire";
pub const SEED_TAG: &str = "thkaguyamod.nue_fire";
pub const WAVE_TAG: &str = "thkaguyamod.murasa_fire";
pub const BUTTERFLY_TAG: &str = "thkaguyamod.yuyuko_fire";
pub const TENKO_TAG: &str = "thkaguyamod.ran_fire";
pub const FROG_TAG: &str = "thkaguyamod.suwako_frog";
pub const LAVA_TAG: &str = "thkaguyamod.tenshi_lava";
pub const RISE_TAG: &str = "thkaguyamod.koakuma_fire";
const TAGS: [&str; 13] = [QUEEN_TAG, RISE_TAG, FROG_TAG, LAVA_TAG, TENKO_TAG, BARRIER_TAG, MEISTER_TAG, TRAP_TAG, WINTER_TAG, NEEDLE_TAG, SEED_TAG, WAVE_TAG, BUTTERFLY_TAG];

/// A cast costs two fifths of a level of experience (VEXP first, at double) and a food point.
const TENTHS: u32 = 8;
const LEVELS: f32 = 0.4;
const HUNGER: i32 = 8;
const RECHARGE: u64 = 15 * 20;

const BARRIER_DAMAGE: f32 = 4.0;
const MEISTER_DAMAGE: f32 = 7.0;
const MEISTER_TRAIL: f32 = 3.0;
const QUEEN_DAMAGE: f32 = 4.0;
const TRAP_DAMAGE: f32 = 4.0;
/// How far off the trap closes when she looks at nothing, and its radius.
const TRAP_AT: f64 = 8.0;
const TRAP_RADIUS: f64 = 5.0;
const WINTER_DAMAGE: f32 = 3.0;
const NEEDLE_DAMAGE: f32 = 3.0;
const SEED_DAMAGE: f32 = 3.0;
const WAVE_DAMAGE: f32 = 4.0;
const BUTTERFLY_DAMAGE: f32 = 4.0;
const TENKO_DAMAGE: f32 = 4.0;
const RISE_DAMAGE: f32 = 4.0;
/// How long Koakuma is lifted, how fast (levitation's level above the first), and how long she
/// then falls slowly.
const RISE_TICKS: i32 = 35;
const RISE_LEVEL: u8 = 3;
const FLOAT_TICKS: i32 = 10 * 20;
/// Blocks a tick she rises.
const RISE_SPEED: f64 = 0.17;

/// Ticks so far, and when each player's is ready again.
static NOW: Mutex<u64> = Mutex::new(0);
static READY: LazyLock<Mutex<HashMap<u128, u64>>> = LazyLock::new(Default::default);

/// The offsets of `side` shots on each side of a square of half-width `half`.
fn square(half: f64, side: i32) -> Vec<(f64, f64)> {
    let mut out = Vec::new();
    for i in 0..side {
        let t = -half + 2.0 * half * f64::from(i) / f64::from(side);
        out.extend([(t, -half), (half, t), (-t, half), (-half, -t)]);
    }
    out
}

fn barrier(f: &mut Fire<'_>, feet: V3, yaw: f32, boost: f32) {
    let colors = [color::PURPLE, color::RED, color::BLUE, color::PURPLE];
    let (sin, cos) = f64::from(yaw).to_radians().sin_cos();
    for ring in 0..4 {
        let half = 1.2 + 0.8 * f64::from(ring);
        for (n, (x, z)) in square(half, 4 + ring).into_iter().enumerate() {
            // Turned to face as she does; it keeps its shape as it spreads, for each goes the
            // faster the farther out it is.
            let off = v3(x * cos - z * sin, 0.0, x * sin + z * cos);
            let from = feet + off + v3(0.0, if n % 2 == 0 { 0.6 } else { 1.3 }, 0.0);
            let speed = 0.35 * off.length() / half;
            let d = shot_full(form::TALISMAN, colors[ring as usize], 0.4, BARRIER_DAMAGE * boost, ring * 5, 45, 0);
            f.shot(from, off.normalize(), 0.0, speed, speed, 0.0, V3::ZERO, d);
        }
    }
}

fn meister(f: &mut Fire<'_>, from: V3, yaw: f32, pitch: f32, boost: f32) {
    for i in 0..9 {
        let way = yaw - 48.0 + 12.0 * i as f32;
        let great = shot_full(form::BIG, color::RED, 0.9, MEISTER_DAMAGE * boost, i * 2, 45, 0);
        f.shot(from, angle(way, pitch), 0.0, 1.3, 1.3, 0.0, V3::ZERO, great);
        for k in 0..4 {
            let aside = (f.rng.float() - 0.5) * 9.0;
            let up = (f.rng.float() - 0.5) * 6.0;
            let speed = 1.1 - 0.15 * f64::from(k);
            let small = shot_full(form::SMALL, color::RED, 0.3, MEISTER_TRAIL * boost, i * 2 + 1, 50, 0);
            f.shot(from, angle(way + aside, pitch + up), 0.0, speed, speed, 0.0, V3::ZERO, small);
        }
    }
}

fn trap(f: &mut Fire<'_>, at: V3, boost: f32) {
    for (ring, (n, tint, high)) in [(16, color::RED, 0.0_f32), (12, color::PURPLE, 40.0)].into_iter().enumerate() {
        for i in 0..n {
            let out = angle(360.0 * i as f32 / n as f32, -high);
            // A shot's time counts its delay.
            let delay = 8 + 12 * ring as i32 + i % 4 * 2;
            let d = shot_full(form::MEDIUM, tint, 0.4, TRAP_DAMAGE * boost, delay, delay + 16, 0);
            f.shot(at + out * TRAP_RADIUS, -out, 0.0, 0.25, 0.8, 0.05, V3::ZERO, d);
        }
    }
}

/// Five arms of bubbles, each a little further round than the one before it.
fn bubbles(f: &mut Fire<'_>, at: V3, yaw: f32, boost: f32) {
    for step in 0..14 {
        for arm in 0..5 {
            let out = angle(yaw + 72.0 * arm as f32 + 11.0 * step as f32, 6.0 * ((step % 3) - 1) as f32);
            let delay = 2 * step;
            let d = shot_full(form::CIRCLE, color::YELLOW, 0.4, QUEEN_DAMAGE * boost, delay, delay + 50, 0);
            f.shot(at + out * 0.8, out, 0.0, 0.5, 0.7, 0.01, V3::ZERO, d);
        }
    }
}

/// Five rings of ice, each a little after the last: level, and a little up and down.
fn winter(f: &mut Fire<'_>, at: V3, boost: f32) {
    for (ring, pitch) in [0.0_f32, -14.0, 10.0, -28.0, 0.0].into_iter().enumerate() {
        for i in 0..16 {
            let out = angle(22.5 * i as f32 + 11.25 * (ring % 2) as f32, pitch);
            let delay = 4 * ring as i32;
            let d = shot_full(form::CRYSTAL, color::AQUA, 0.3, WINTER_DAMAGE * boost, delay, delay + 20, 0);
            f.shot(at + out * 0.8, out, 0.0, 0.5, 0.5, 0.0, V3::ZERO, d);
        }
    }
}

/// Six rings, each from where she has risen to by then: out and a little down, turned between the
/// last ring's.
fn updraft(f: &mut Fire<'_>, at: V3, yaw: f32, boost: f32) {
    for ring in 0..6 {
        let delay = 6 * ring;
        let from = at + v3(0.0, RISE_SPEED * f64::from(delay), 0.0);
        for i in 0..14 {
            let out = angle(yaw + 360.0 / 14.0 * (i as f32 + 0.5 * (ring % 2) as f32), 6.0 + 5.0 * ring as f32);
            let (kind, tint) = if ring % 2 == 0 { (form::MEDIUM, color::RED) } else { (form::KUNAI, color::PURPLE) };
            let d = shot_full(kind, tint, 0.4, RISE_DAMAGE * boost, delay, delay + 45, 0);
            f.shot(from + out * 0.8, out, 0.0, 0.5, 0.9, 0.02, V3::ZERO, d);
        }
    }
}

/// Lifts her, and lets her down softly.
fn lift(host: &mut dyn ServerHost, me: u32) {
    let Some(living) = host.entity(me).and_then(|e| host.living(e)) else { return };
    for (effect, ticks, level) in [("minecraft:levitation", RISE_TICKS, RISE_LEVEL), ("minecraft:slow_falling", RISE_TICKS + FLOAT_TICKS, 0)] {
        if let Some(key) = host.effect_key(effect) {
            living.add_effect(host, &mod_api::ActiveEffect::new(key, ticks, level.into(), false, false, true));
        }
    }
}

/// Three volleys of needles where she looks, five side by side.
fn needles(f: &mut Fire<'_>, from: V3, yaw: f32, pitch: f32, boost: f32) {
    for volley in 0..3 {
        for i in -2..=2 {
            let way = angle(yaw + 5.0 * i as f32, pitch);
            let delay = 5 * volley;
            let d = shot_full(form::NEEDLE, color::RED, 0.3, NEEDLE_DAMAGE * boost, delay, delay + 40, 0);
            f.shot(from, way, 0.0, 1.8, 1.8, 0.0, V3::ZERO, d);
        }
    }
}

/// Three waves of seeds, each a loose fan of three colours, each wave between the last one's.
fn seeds(f: &mut Fire<'_>, from: V3, yaw: f32, pitch: f32, boost: f32) {
    let colors = [color::RED, color::GREEN, color::BLUE];
    for wave in 0..3 {
        for i in -2..=2_i32 {
            let aside = 9.0 * i as f32 + 3.0 * (wave - 1) as f32;
            let tint = colors[(i + 2 + wave) as usize % 3];
            let delay = 6 * wave;
            let d = shot_full(form::MEDIUM, tint, 0.4, SEED_DAMAGE * boost, delay, delay + 50, 0);
            f.shot(from, angle(yaw + aside, pitch), 0.0, 0.8, 1.2, 0.02, V3::ZERO, d);
        }
    }
}

/// Three walls eleven wide and three high; the higher the water the faster, so each curls over.
fn tsunami(f: &mut Fire<'_>, feet: V3, yaw: f32, boost: f32) {
    let ahead = angle(yaw, 0.0);
    let side = angle(yaw + 90.0, 0.0);
    for wave in 0..3 {
        for i in -5..=5_i32 {
            for high in 0..3 {
                let from = feet + ahead * 0.8 + side * (0.9 * f64::from(i)) + v3(0.0, 0.4 + 0.8 * f64::from(high), 0.0);
                let speed = 0.6 + 0.06 * f64::from(high);
                let tint = if high == 2 { color::AQUA } else { color::BLUE };
                let delay = 10 * wave;
                let d = shot_full(form::PEARL, tint, 0.6, WAVE_DAMAGE * boost, delay, delay + 45, 0);
                f.shot(from, ahead, 0.0, speed, speed + 0.3, 0.02, V3::ZERO, d);
            }
        }
    }
}

/// Five rings of twelve, each turned between the last and tipped another way.
fn butterflies(f: &mut Fire<'_>, at: V3, yaw: f32, boost: f32) {
    for (ring, pitch) in [0.0_f32, -18.0, 8.0, -36.0, 0.0].into_iter().enumerate() {
        for i in 0..12 {
            let out = angle(yaw + 30.0 * i as f32 + 15.0 * (ring % 2) as f32, pitch);
            let delay = 6 * ring as i32;
            let tint = if (i + ring) % 2 == 0 { color::PURPLE } else { color::RED };
            let d = shot_full(form::BUTTERFLY, tint, 0.5, BUTTERFLY_DAMAGE * boost, delay, delay + 50, 0);
            f.shot(at + out * 0.8, out, 0.0, 0.25, 0.7, 0.015, V3::ZERO, d);
        }
    }
}

/// Eight fires close around her one way, then eight farther out the other, each a ring of eight.
fn tenko(f: &mut Fire<'_>, at: V3, yaw: f32, boost: f32) {
    for (turn, (way, far, tint)) in [(1.0_f32, 2.5, color::YELLOW), (-1.0, 4.5, color::BLUE)].into_iter().enumerate() {
        for i in 0..8 {
            let fire = at + angle(yaw + way * 45.0 * i as f32 + 22.5 * turn as f32, 0.0) * far;
            let delay = 6 + 24 * turn as i32 + 3 * i;
            for k in 0..8 {
                let pitch = if k % 2 == 0 { 0.0 } else { -12.0 };
                let d = shot_full(form::MEDIUM, tint, 0.4, TENKO_DAMAGE * boost, delay, delay + 45, 0);
                f.shot(fire, angle(yaw + 45.0 * k as f32 + 11.0 * i as f32, pitch), 0.0, 0.3, 0.8, 0.02, V3::ZERO, d);
            }
        }
    }
}

fn fire(host: &mut dyn ServerHost, p: &Caster, tag: &str, now: u64) {
    let me = p.entity_id as u32;
    if let Some(ready) = READY.lock().ok().and_then(|r| r.get(&p.uuid).copied()).filter(|r| !p.rested && now < *r) {
        host.action_bar(p.uuid, Text::literal(format!("Recharging: {}s", (ready - now).div_ceil(20))));
        return;
    }
    if !pay_levels(host, p, TENTHS, LEVELS) {
        host.action_bar(p.uuid, Text::literal("Needs experience or VEXP"));
        return;
    }
    if p.game_mode != 1 {
        hunger(host, p, HUNGER);
    }
    if let Ok(mut r) = READY.lock() {
        r.retain(|_, t| now < *t);
        r.insert(p.uuid, now + RECHARGE);
    }
    let boost = spell_boost(host, me);
    let feet = V3::from_array(p.position);
    let look = angle(p.yaw, p.pitch);
    let eye = feet + v3(0.0, f64::from(p.eye_height), 0.0);
    let noise = match tag {
        BARRIER_TAG => {
            crate::fire_now(&p.dimension, me, |f| barrier(f, feet, p.yaw, boost));
            ("minecraft:entity.evoker.cast_spell", 0.7)
        }
        FROG_TAG => {
            crate::suwako::drop_frog(host, p, boost);
            ("minecraft:entity.frog.long_jump", 0.6)
        }
        LAVA_TAG => {
            crate::tenshi::erupt(host, p, boost);
            ("minecraft:entity.generic.explode", 0.6)
        }
        TENKO_TAG => {
            let middle = feet + v3(0.0, f64::from(p.eye_height) * 0.6, 0.0);
            crate::fire_now(&p.dimension, me, |f| tenko(f, middle, p.yaw, boost));
            ("minecraft:entity.fox.screech", 0.8)
        }
        MEISTER_TAG => {
            crate::fire_now(&p.dimension, me, |f| meister(f, eye + look * 0.8, p.yaw, p.pitch, boost));
            ("minecraft:entity.blaze.shoot", 0.6)
        }
        QUEEN_TAG => {
            let middle = feet + v3(0.0, f64::from(p.eye_height) * 0.6, 0.0);
            crate::fire_now(&p.dimension, me, |f| bubbles(f, middle, p.yaw, boost));
            ("minecraft:block.bubble_column.upwards_ambient", 1.2)
        }
        WINTER_TAG => {
            let middle = feet + v3(0.0, f64::from(p.eye_height) * 0.6, 0.0);
            crate::cirno::chill(crate::fire_now(&p.dimension, me, |f| winter(f, middle, boost)));
            ("minecraft:block.glass.break", 0.8)
        }
        RISE_TAG => {
            let middle = feet + v3(0.0, f64::from(p.eye_height) * 0.6, 0.0);
            crate::fire_now(&p.dimension, me, |f| updraft(f, middle, p.yaw, boost));
            lift(host, me);
            ("minecraft:entity.bat.takeoff", 0.7)
        }
        NEEDLE_TAG => {
            crate::seija::needles(crate::fire_now(&p.dimension, me, |f| needles(f, eye + look * 0.8, p.yaw, p.pitch, boost)));
            ("minecraft:entity.arrow.shoot", 1.6)
        }
        SEED_TAG => {
            crate::nue::seeds(crate::fire_now(&p.dimension, me, |f| seeds(f, eye + look * 0.8, p.yaw, p.pitch, boost)));
            ("minecraft:entity.illusioner.prepare_mirror", 1.2)
        }
        WAVE_TAG => {
            crate::fire_now(&p.dimension, me, |f| tsunami(f, feet, p.yaw, boost));
            ("minecraft:entity.player.splash.high_speed", 0.6)
        }
        BUTTERFLY_TAG => {
            let middle = feet + v3(0.0, f64::from(p.eye_height) * 0.6, 0.0);
            crate::fire_now(&p.dimension, me, |f| butterflies(f, middle, p.yaw, boost));
            ("minecraft:entity.allay.item_thrown", 0.5)
        }
        _ => {
            let at = crate::find_target(host, p).map_or(eye + look * TRAP_AT, |(_, at)| at);
            crate::fire_now(&p.dimension, me, |f| trap(f, at, boost));
            ("minecraft:entity.vex.charge", 0.7)
        }
    };
    sound(host, p, noise.0, noise.1);
}

pub fn tick(host: &mut dyn ServerHost) {
    let now = NOW.lock().map_or(0, |mut n| {
        *n += 1;
        *n
    });
    for p in host.casters() {
        let me = p.entity_id as u32;
        for tag in TAGS {
            if has_tag(host, me, tag) {
                if let Some(e) = host.entity(me) {
                    let _ = e.remove_tag(host, tag);
                }
                fire(host, &p, tag, now);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::shot::Shot;
    use crate::vec::Rng;

    fn shots(f: impl FnOnce(&mut Fire<'_>)) -> Vec<Shot> {
        let (mut out, mut rng) = (Vec::new(), Rng::new(7));
        f(&mut Fire { out: &mut out, rng: &mut rng });
        out
    }

    #[test]
    fn the_barrier_is_four_squares_that_keep_their_shape() {
        let mut all = shots(|f| barrier(f, V3::ZERO, 0.0, 1.0));
        assert_eq!(all.len(), 4 * (4 + 5 + 6 + 7));
        for s in &mut all {
            while s.count < 20 {
                assert!(s.step());
            }
        }
        for ring in all.chunk_by(|a, b| a.delay == b.delay) {
            let half = |s: &Shot| s.pos.x.abs().max(s.pos.z.abs());
            assert!(ring.iter().all(|s| (half(s) - half(&ring[0])).abs() < 1e-3), "still a square");
            assert!(half(&ring[0]) > 5.0);
        }
    }

    #[test]
    fn tenko_lights_fires_all_around() {
        let mut all = shots(|f| tenko(f, V3::ZERO, 30.0, 1.0));
        assert_eq!(all.len(), 128);
        assert!(all.iter().all(|s| (2.4..4.6).contains(&s.pos.length())));
        for s in &mut all {
            while s.step() {}
        }
        for (x, z) in [(1.0, 0.0), (-1.0, 0.0), (0.0, 1.0), (0.0, -1.0)] {
            assert!(all.iter().any(|s| s.pos.x * x + s.pos.z * z > 10.0));
        }
    }

    #[test]
    fn the_trap_closes_on_its_middle() {
        let at = v3(3.0, 70.0, -4.0);
        for mut s in shots(|f| trap(f, at, 1.0)) {
            let mut near = f64::MAX;
            while s.step() {
                near = near.min((s.pos - at).length());
            }
            assert!(near < 0.5, "{near}");
        }
    }

    #[test]
    fn winter_reaches_all_around() {
        let at = v3(0.0, 64.0, 0.0);
        let mut all = shots(|f| winter(f, at, 1.0));
        assert_eq!(all.len(), 80);
        for s in &mut all {
            let mut far = 0.0_f64;
            while s.step() {
                far = far.max((s.pos - at).length());
            }
            assert!((7.0..13.0).contains(&far), "{far}");
        }
        for (x, z) in [(1.0, 0.0), (-1.0, 0.0), (0.0, 1.0), (0.0, -1.0)] {
            assert!(all.iter().any(|s| s.pos.x * x + s.pos.z * z > 5.0));
        }
    }

    #[test]
    fn the_updraft_climbs_with_her() {
        let all = shots(|f| updraft(f, V3::ZERO, 0.0, 1.0));
        assert_eq!(all.len(), 84);
        let top = all.iter().map(|s| s.pos.y).fold(f64::MIN, f64::max);
        assert!((4.0..6.0).contains(&top), "{top}");
        assert!(all.iter().all(|s| s.angle.y < 0.0));
    }

    #[test]
    fn needles_go_where_she_looks() {
        let all = shots(|f| needles(f, V3::ZERO, 90.0, 0.0, 1.0));
        assert_eq!(all.len(), 15);
        assert!(all.iter().all(|s| s.motion.x < -1.7));
    }

    #[test]
    fn seeds_come_in_three_colours() {
        let all = shots(|f| seeds(f, V3::ZERO, 0.0, 0.0, 1.0));
        assert_eq!(all.len(), 15);
        for c in [color::RED, color::GREEN, color::BLUE] {
            assert_eq!(all.iter().filter(|s| s.color == c).count(), 5);
        }
    }

    #[test]
    fn the_tsunami_is_a_wall_that_goes_ahead() {
        let all = shots(|f| tsunami(f, V3::ZERO, 0.0, 1.0));
        assert_eq!(all.len(), 99);
        assert!(all.iter().all(|s| s.motion.z > 0.5 && s.motion.x.abs() < 1e-6));
        let wide = all.iter().map(|s| s.pos.x).fold(f64::MIN, f64::max) - all.iter().map(|s| s.pos.x).fold(f64::MAX, f64::min);
        assert!(wide > 8.9, "{wide}");
    }

    #[test]
    fn butterflies_open_all_around() {
        let all = shots(|f| butterflies(f, V3::ZERO, 0.0, 1.0));
        assert_eq!(all.len(), 60);
        for (x, z) in [(1.0, 0.0), (-1.0, 0.0), (0.0, 1.0), (0.0, -1.0)] {
            assert!(all.iter().any(|s| s.angle.x * x + s.angle.z * z > 0.9));
        }
    }

    #[test]
    fn the_sweep_has_nine_great_shots() {
        let all = shots(|f| meister(f, V3::ZERO, 0.0, 0.0, 1.0));
        assert_eq!(all.iter().filter(|s| s.form == form::BIG).count(), 9);
        assert_eq!(all.len(), 45);
    }
}
