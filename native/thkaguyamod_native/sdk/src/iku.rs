//! Iku's Ribbon, a whip: the attack key lashes it out, one way, then the other, then over her head;
//! it goes far, through all it meets, and stings most with its end. The use key sends wind that
//! bursts where it lands as a Breeze's does, throwing enemies up and away, and a gust of it lifts her. And her spells: lightning, readied and then charged for as long as she
//! sneaks, and rain.

use std::collections::HashMap;
use std::sync::{LazyLock, Mutex};
use std::time::Duration;

use mod_api::{ClipBlock, ClipFluid, ServerHost, Text};

use crate::items::{color, cooled, sound};
use crate::props::{Drawn, Thing, puff};
use crate::sdk::{Caster, SpellHost};
use crate::seiga::{charge_boost, has_tag, hunger, pay_levels, pe_boost, spell_boost};
use crate::shot::{Shot, form, shot_full};
use crate::vec::{V3, angle, v3};

pub const RIBBON: &str = "lunatic:iku_ribbon";
pub const LIGHTNING_TAG: &str = "thkaguyamod.iku_lightning";
pub const RAIN_TAG: &str = "thkaguyamod.iku_rain";

const LONG: f64 = 6.0;
const LASTS: u32 = 7;
const DAMAGE: f32 = 6.0;
/// With the last third of it.
const TIP_DAMAGE: f32 = 9.0;
/// Over her head, the third in a row.
const CRACK: f32 = 1.35;
const LASH_LEVELS: f32 = 0.02;
const WIND_LEVELS: f32 = 0.05;
const WIND_DAMAGE: f32 = 3.0;
const WIND_TICKS: i32 = 35;
/// A burst reaches as far as a Breeze's; at its middle it throws this hard, away and up.
const BURST: f64 = 3.0;
const THROWS: (f64, f64) = (0.8, 0.95);
/// Lashes closer together than this follow on each other.
const ROW: u64 = 30;

const STEP_TICKS: u32 = 20;
const STEPS: u32 = 4;
/// In levels: the strike itself, and each step of charge.
const BOLT_LEVELS: f32 = 0.5;
const STEP_LEVELS: f32 = 0.25;
const BOLT_DAMAGE: f32 = 10.0;
const STEP_DAMAGE: f32 = 6.0;
const FAR: f64 = 48.0;
const RAIN_TICKS: i32 = 20 * 180;
const RAIN_REST: u64 = 20 * 60;

#[derive(Clone, Copy, Debug, PartialEq)]
enum Way {
    Right,
    Left,
    Over,
}

struct Lash {
    entity: u32,
    way: Way,
    age: u32,
    hit: Vec<u32>,
}

/// A gust that flies: whose, of which use, and where it was last.
struct Gust {
    owner: u32,
    of: u64,
    dimension: String,
    at: V3,
    seen: u64,
    spent: bool,
    /// How much further than a plain one it reaches and throws.
    strong: f64,
}

#[derive(Default)]
struct State {
    now: u64,
    lashes: HashMap<u128, Lash>,
    last: HashMap<u128, (Way, u64)>,
    /// Ticks each has charged.
    charge: HashMap<u128, u32>,
    rain: u64,
    gusts: HashMap<u32, Gust>,
    /// Whom each use has thrown, until when it is remembered: five gusts throw once.
    thrown: HashMap<(u64, u32), u64>,
}

static STATE: LazyLock<Mutex<State>> = LazyLock::new(Default::default);

fn eye(p: &Caster) -> V3 {
    V3::from_array(p.position) + v3(0.0, f64::from(p.eye_height), 0.0)
}

fn pays(host: &mut dyn ServerHost, p: &Caster, levels: f32) -> bool {
    if p.game_mode == 1 {
        return true;
    }
    if crate::gun::pay(host, p, levels) {
        hunger(host, p, 1);
        return true;
    }
    if cooled(p.uuid, "iku_xp", Duration::from_secs(2)) {
        host.action_bar(p.uuid, Text::literal("Needs experience or VEXP"));
    }
    false
}

/// The attack key.
pub fn lash(host: &mut dyn ServerHost, p: &Caster) {
    if !cooled(p.uuid, "iku_lash", Duration::from_millis(450)) || !pays(host, p, LASH_LEVELS) {
        return;
    }
    let Ok(way) = STATE.lock().map(|mut s| {
        let now = s.now;
        let way = match s.last.get(&p.uuid) {
            Some((Way::Right, t)) if now - t < ROW => Way::Left,
            Some((Way::Left, t)) if now - t < ROW => Way::Over,
            _ => Way::Right,
        };
        s.last.insert(p.uuid, (way, now));
        s.lashes.insert(p.uuid, Lash { entity: p.entity_id as u32, way, age: 0, hit: Vec::new() });
        way
    }) else {
        return;
    };
    sound(host, p, "minecraft:entity.fishing_bobber.throw", if way == Way::Over { 0.5 } else { 0.7 });
}

/// Where its end is `age` ticks in, from her hand, and how far the ribbon's middle trails.
fn end(way: Way, age: u32, yaw: f32, pitch: f32) -> (V3, V3) {
    let t = (age as f32 / LASTS as f32).min(1.0);
    // Out quickly, and drawn in a little at the last.
    let long = LONG * f64::from((t * 2.5).min(1.0)) * if t > 0.85 { 0.8 } else { 1.0 };
    let side = angle(yaw + 90.0, 0.0);
    match way {
        Way::Over => {
            let at = angle(yaw, (pitch - 75.0 + 90.0 * t).clamp(-90.0, 90.0));
            (at * (long * 1.1), v3(0.0, 1.4 * f64::from(1.0 - t), 0.0))
        }
        _ => {
            let from = if way == Way::Right { 1.0 } else { -1.0 };
            let at = angle(yaw + 65.0 * from * (1.0 - 2.0 * t), pitch);
            (at * long, side * (1.5 * f64::from(from)) + v3(0.0, 0.3, 0.0))
        }
    }
}

fn whip(host: &mut dyn ServerHost, p: &Caster, l: &mut Lash) -> (V3, V3) {
    let hand = eye(p) - v3(0.0, 0.35, 0.0);
    let (mut off, trail) = end(l.way, l.age, p.yaw, p.pitch);
    let far = off.length().max(1e-6);
    let dir = off * (1.0 / far);
    let wall = host.level(&p.dimension).and_then(|v| v.clip(host, hand.array(), (hand + off).array(), ClipBlock::Collider, ClipFluid::None)).filter(|h| !h.miss);
    if let Some(h) = wall {
        off = V3::from_array(h.location) - hand;
    }
    let reach = off.length().max(0.1);
    let met: Vec<(u32, f64)> = crate::bodies(host, &p.dimension)
        .into_iter()
        .filter(|(id, kind, _)| *id != l.entity && !kind.starts_with("alice_dolls:") && !l.hit.contains(id))
        .filter_map(|(id, _, b)| Some((id, crate::ray_box(hand, dir, reach, crate::grow(b, 0.35))?)))
        .collect();
    for (id, d) in met {
        l.hit.push(id);
        let tip = d > LONG * 0.6;
        let harm = if tip { TIP_DAMAGE } else { DAMAGE } * if l.way == Way::Over { CRACK } else { 1.0 } * pe_boost(host, l.entity);
        let _ = host.hurt_in(&p.dimension, id, harm, "minecraft:mob_attack", Some(l.entity));
        if tip {
            sound(host, p, "minecraft:entity.firework_rocket.blast", 1.7);
        }
    }
    (hand + off, trail)
}

/// How far a held use key has charged the ribbon (Gensokyo Flight says, in tenths), for the wind
/// alone, or Reisen her gun. The damage it adds is Flight's.
const CHARGED_TAG: &str = "gensokyo_flight.charged.";

fn tenths(tag: &str) -> Option<f64> {
    tag.strip_prefix(CHARGED_TAG)?.parse::<u8>().ok().map(|n| f64::from(n.min(10)) / 10.0)
}

/// How far the weapon in her hands is charged, 0 with none.
pub(crate) fn charged(host: &dyn ServerHost, me: u32) -> f64 {
    host.entity(me).and_then(|e| e.tags(host)).and_then(|t| t.iter().find_map(|t| tenths(t))).unwrap_or(0.0)
}

/// The use key: wind before her, and a gust under her. Held, it throws harder and wider.
pub fn wind(host: &mut dyn ServerHost, p: &Caster) {
    if !cooled(p.uuid, "iku_wind", Duration::from_millis(1200)) || !pays(host, p, WIND_LEVELS) {
        return;
    }
    let look = angle(p.yaw, p.pitch);
    let from = eye(p) + look * 0.8;
    let me = p.entity_id as u32;
    let strong = 1.0 + charged(host, me);
    let ids = crate::fire_now(&p.dimension, me, |f| {
        let d = shot_full(form::WIND, color::AQUA, 0.9, WIND_DAMAGE, 0, WIND_TICKS, 0);
        f.wide(from, look, 0.0, 9999, 1.0, 1.5, 0.03, V3::ZERO, d, 5, 44.0, 0.3, 0.0);
    });
    if let Ok(mut s) = STATE.lock() {
        let now = s.now;
        s.gusts.extend(ids.into_iter().map(|id| (id, Gust { owner: me, of: now, dimension: p.dimension.clone(), at: from, seen: now, spent: false, strong })));
    }
    if let Some(e) = host.entity(p.entity_id as u32) {
        let _ = e.reset_fall_distance(host);
        // Less than a wind charge at her feet.
        let _ = e.push(host, [look.x * 0.45, 0.55, look.z * 0.45]);
    }
    puff(host, &p.dimension, "minecraft:gust", V3::from_array(p.position) + v3(0.0, 0.2, 0.0), 0.3, 0.0, 2);
    sound(host, p, "minecraft:entity.breeze.wind_burst", 1.3);
}

/// Before the shots of a level move: where her gusts are.
pub fn watch(shots: &[Shot]) {
    let Ok(mut s) = STATE.lock() else { return };
    if s.gusts.is_empty() {
        return;
    }
    let now = s.now;
    for shot in shots {
        if let Some(g) = s.gusts.get_mut(&shot.id) {
            g.at = shot.pos;
            g.seen = now;
            // Blown out in the air, it bursts on nothing.
            g.spent = shot.count + 1 >= WIND_TICKS;
        }
    }
}

/// How a burst at `at`, `strong` times a plain one, throws whose middle is `body`: nothing past its
/// reach, weaker further off.
fn thrown(at: V3, body: V3, strong: f64) -> Option<V3> {
    let off = body - at;
    let far = off.length();
    let reach = BURST * strong;
    if far > reach {
        return None;
    }
    let strong = strong * (1.0 - far / (2.0 * reach));
    let flat = v3(off.x, 0.0, off.z);
    let away = if flat.length() > 1e-6 { flat.normalize() } else { V3::ZERO };
    Some(away * (THROWS.0 * strong) + v3(0.0, THROWS.1 * strong, 0.0))
}

/// The gusts that landed since the last tick burst.
fn burst(host: &mut dyn ServerHost) {
    let landed: Vec<Gust> = {
        let Ok(mut s) = STATE.lock() else { return };
        let now = s.now;
        s.thrown.retain(|_, until| now < *until);
        s.gusts.extract_if(|_, g| now > g.seen + 2).map(|(_, g)| g).filter(|g| !g.spent).collect()
    };
    for g in landed {
        for (id, kind, b) in crate::bodies(host, &g.dimension) {
            let body = crate::middle(b);
            if id == g.owner || kind.starts_with("alice_dolls:") || crate::own_pet(host, id, &kind, g.owner) {
                continue;
            }
            let Some(way) = thrown(g.at, body, g.strong) else { continue };
            if crate::suwako::stopped(host, &g.dimension, g.at, body).is_some() {
                continue;
            }
            let first = STATE.lock().is_ok_and(|mut s| {
                let until = s.now + 60;
                s.thrown.insert((g.of, id), until).is_none()
            });
            if first {
                host.push_mob(&g.dimension, id, way.array());
            }
        }
        puff(host, &g.dimension, "minecraft:gust", g.at, 0.4, 0.0, 2);
        crate::suwako::noise(host, &g.dimension, g.at, "minecraft:entity.breeze.wind_burst", 0.7, 1.0);
    }
}

/// What `steps` of charge make of a bolt: its damage and its reach.
fn bolt(steps: u32) -> (f32, f64) {
    (BOLT_DAMAGE + STEP_DAMAGE * steps as f32, 2.0 + 0.5 * f64::from(steps))
}

fn strike(host: &mut dyn ServerHost, p: &Caster, steps: u32) {
    let me = p.entity_id as u32;
    let (from, look) = (eye(p), angle(p.yaw, p.pitch));
    let seen = crate::find_target(host, p).map(|(_, at)| at);
    let to = from + look * FAR;
    let Some(level) = host.level(&p.dimension) else { return };
    let block = level.clip(host, from.array(), to.array(), ClipBlock::Collider, ClipFluid::None).filter(|h| !h.miss).map_or(to, |h| V3::from_array(h.location));
    let at = seen.unwrap_or(block);
    let foot = level.clip(host, at.array(), (at - v3(0.0, 4.0, 0.0)).array(), ClipBlock::Collider, ClipFluid::None).filter(|h| !h.miss).map_or(at, |h| V3::from_array(h.location));
    let (harm, reach) = bolt(steps);
    let harm = harm * charge_boost(host, me, steps as f32 / STEPS as f32) * spell_boost(host, me);
    // Only the sight of lightning: it sets nothing on fire and turns no villager.
    let _ = level.strike_lightning(host, foot.array(), true);
    if steps >= STEPS {
        for i in 0..4 {
            let _ = level.strike_lightning(host, (foot + angle(45.0 + 90.0 * i as f32, 0.0) * 2.5).array(), true);
        }
    }
    level.play_sound(host, "thkaguyamod:iku.smite", foot.array(), mod_api::SoundSource::Players, 1.0, 1.1 - 0.08 * steps as f32);
    for (id, kind, b) in crate::bodies(host, &p.dimension) {
        if id == me || kind.starts_with("alice_dolls:") || crate::own_pet(host, id, &kind, me) || (crate::middle(b) - at).length() > reach {
            continue;
        }
        let _ = host.hurt_in(&p.dimension, id, harm, "minecraft:lightning_bolt", Some(me));
    }
}

fn charging(host: &mut dyn ServerHost, p: &Caster, ticks: u32) -> Option<u32> {
    let steps = (ticks / STEP_TICKS).min(STEPS);
    if p.sneaking {
        if ticks >= STEP_TICKS * STEPS {
            return Some(ticks);
        }
        let next = ticks + 1;
        if next % STEP_TICKS == 0 {
            if p.game_mode != 1 && !crate::gun::pay(host, p, STEP_LEVELS) {
                host.action_bar(p.uuid, Text::literal("Needs experience or VEXP to charge further"));
                return Some(ticks - (STEP_TICKS - 1));
            }
            if p.game_mode != 1 {
                hunger(host, p, 2);
            }
            host.action_bar(p.uuid, Text::literal(format!("Lightning: {} of {STEPS}", next / STEP_TICKS)));
            sound(host, p, "minecraft:block.respawn_anchor.charge", 1.0 + 0.2 * (next / STEP_TICKS) as f32);
        }
        if next % 4 == 0 {
            puff(host, &p.dimension, "minecraft:electric_spark", V3::from_array(p.position) + v3(0.0, 1.0, 0.0), 0.4, 0.3, 2 + steps as i32);
        }
        return Some(next);
    }
    if ticks == 0 {
        return Some(0);
    }
    if p.game_mode != 1 && !pay_levels(host, p, 10, BOLT_LEVELS) {
        host.action_bar(p.uuid, Text::literal("Needs experience or VEXP"));
    } else {
        if p.game_mode != 1 {
            hunger(host, p, 4);
        }
        strike(host, p, steps);
    }
    None
}

fn rain(host: &mut dyn ServerHost, p: &Caster, now: u64) {
    let ready = STATE.lock().map_or(0, |s| s.rain);
    if now < ready && !p.rested {
        host.action_bar(p.uuid, Text::literal(format!("The sky needs {}s", (ready - now).div_ceil(20))));
        return;
    }
    let Some(level) = host.level(&p.dimension) else { return };
    let wet = level.weather(host).is_some_and(|w| w.0 > 0.2);
    if p.game_mode != 1 && !pay_levels(host, p, 8, 0.4) {
        host.action_bar(p.uuid, Text::literal("Needs experience or VEXP"));
        return;
    }
    let done = if wet { level.set_weather(host, RAIN_TICKS, 0, false, false) } else { level.set_weather(host, 0, RAIN_TICKS, true, false) };
    if !done {
        host.action_bar(p.uuid, Text::literal("There is no sky to rain from here"));
        return;
    }
    if p.game_mode != 1 {
        hunger(host, p, 8);
    }
    if let Ok(mut s) = STATE.lock() {
        s.rain = now + RAIN_REST;
    }
    host.action_bar(p.uuid, Text::literal(if wet { "The rain stops" } else { "It begins to rain" }));
    sound(host, p, "minecraft:entity.lightning_bolt.thunder", 0.8);
}

/// Each server tick.
pub fn tick(host: &mut dyn ServerHost, drawn: &mut Vec<(String, Drawn)>) {
    let Ok((now, mut lashes, mut charge)) = STATE.lock().map(|mut s| {
        s.now += 1;
        (s.now, std::mem::take(&mut s.lashes), std::mem::take(&mut s.charge))
    }) else {
        return;
    };
    burst(host);
    let mut kept = HashMap::new();
    let mut charged = HashMap::new();
    for p in host.casters() {
        let me = p.entity_id as u32;
        if let Some(mut l) = lashes.remove(&p.uuid).filter(|l| l.entity == me && p.health > 0.0) {
            l.age += 1;
            let (at, way) = whip(host, &p, &mut l);
            drawn.push((p.dimension.clone(), Drawn::Thing { what: Thing::Whip, owner: me, at, way }));
            if l.age < LASTS {
                kept.insert(p.uuid, l);
            }
        }
        for tag in [LIGHTNING_TAG, RAIN_TAG] {
            if !has_tag(host, me, tag) {
                continue;
            }
            let done = if tag == RAIN_TAG {
                rain(host, &p, now);
                true
            } else {
                match charging(host, &p, charge.remove(&p.uuid).unwrap_or(0)) {
                    Some(t) => {
                        charged.insert(p.uuid, t);
                        false
                    }
                    None => true,
                }
            };
            if done && let Some(e) = host.entity(me) {
                let _ = e.remove_tag(host, tag);
            }
        }
    }
    if let Ok(mut s) = STATE.lock() {
        s.lashes.extend(kept);
        s.charge = charged;
        s.last.retain(|_, l| now - l.1 < ROW);
    }
}

pub fn forget() {
    if let Ok(mut s) = STATE.lock() {
        *s = State::default();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_sweeps_across_and_over() {
        for (way, sign) in [(Way::Right, 1.0), (Way::Left, -1.0)] {
            let side = angle(90.0, 0.0);
            let across = |age| {
                let at = end(way, age, 0.0, 0.0).0;
                at.x * side.x + at.z * side.z
            };
            assert!(across(1) * sign > 0.0 && across(LASTS) * sign < 0.0);
        }
        assert!(end(Way::Over, 1, 0.0, 0.0).0.y > 0.0 && end(Way::Over, LASTS, 0.0, 0.0).0.y < 0.0);
        assert!((0..=LASTS).all(|a| end(Way::Over, a, 0.0, 0.0).0.length() < 7.0));
        assert!(end(Way::Right, 4, 0.0, 0.0).0.length() > 5.9);
    }

    #[test]
    fn a_burst_throws_up_and_away() {
        let near = thrown(V3::ZERO, v3(0.5, 0.5, 0.0), 1.0).unwrap();
        let far = thrown(V3::ZERO, v3(2.5, 0.5, 0.0), 1.0).unwrap();
        assert!(near.x > 0.5 && near.y > 0.7 && near.z == 0.0);
        assert!(far.x > 0.0 && far.x < near.x && far.y < near.y);
        assert!(thrown(V3::ZERO, v3(0.0, 1.0, 0.0), 1.0).unwrap().y > 0.7);
        assert_eq!(thrown(V3::ZERO, v3(3.1, 0.0, 0.0), 1.0), None);
        // Charged, it reaches further and throws harder.
        assert!(thrown(V3::ZERO, v3(3.1, 0.0, 0.0), 1.5).is_some());
        assert!(thrown(V3::ZERO, v3(0.5, 0.5, 0.0), 1.5).unwrap().y > near.y);
        assert_eq!((tenths("gensokyo_flight.charged.5"), tenths("other")), (Some(0.5), None));
    }

    #[test]
    fn charge_makes_more_of_a_bolt() {
        assert_eq!(bolt(0), (10.0, 2.0));
        assert_eq!(bolt(STEPS), (34.0, 4.0));
    }
}
