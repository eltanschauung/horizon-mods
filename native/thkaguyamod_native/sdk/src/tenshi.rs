//! Tenshi's Keystone Drill: a spear's reach with the attack key; held out with the use key it drills
//! whatever is before her, and used on the ground it is thrown down there and danmaku bursts up.
//! And her spell: lava that breaks out of the ground around her, ring after ring.

use std::collections::HashMap;
use std::sync::{LazyLock, Mutex};
use std::time::Duration;

use mod_api::{BlockFace, ClipBlock, ClipFluid, Hand, ItemPlace, ServerHost, Text};

use crate::items::{color, cooled, sound};
use crate::pattern::{Fire, gravity};
use crate::props::{Drawn, Thing, puff};
use crate::sdk::{Caster, SpellHost};
use crate::seiga::{hunger, pe_boost};
use crate::shot::{form, shot_full, special};
use crate::vec::{V3, angle, v3};

pub const DRILL: &str = "lunatic:tenshi_keystone_drill";
/// A bite of the drill every half second.
const BITE_TICKS: u64 = 10;
const BITE_DAMAGE: f32 = 5.0;
const BITE_LEVELS: f32 = 0.02;
const REACH: f64 = 4.0;
const THROW_LEVELS: f32 = 0.1;
/// And a food point, saturation first; without one it is not thrown.
const THROW_FOOD: i32 = 16;
const THROW_DAMAGE: f32 = 10.0;
const THROW_REACH: f64 = 3.0;
const SHOT_DAMAGE: f32 = 4.0;
/// Ticks to the ground, and until it is in her hand again.
const FLIES: u32 = 5;
const STUCK: u32 = 24;
const LAVA_DAMAGE: f32 = 5.0;
/// The rings of lava: how far off, how many, and when.
const RINGS: [(f64, i32, i32); 3] = [(3.0, 6, 0), (5.5, 10, 12), (8.0, 14, 24)];

struct Slam {
    entity: u32,
    dimension: String,
    from: V3,
    to: V3,
    age: u32,
}

struct Vent {
    dimension: String,
    at: V3,
    when: u64,
}

#[derive(Default)]
struct State {
    now: u64,
    slams: HashMap<u128, Slam>,
    vents: Vec<Vent>,
}

static STATE: LazyLock<Mutex<State>> = LazyLock::new(Default::default);

fn eye(p: &Caster) -> V3 {
    V3::from_array(p.position) + v3(0.0, f64::from(p.eye_height), 0.0)
}

fn pays(host: &mut dyn ServerHost, p: &Caster, levels: f32, food: i32) -> bool {
    if p.game_mode == 1 {
        return true;
    }
    if crate::gun::pay(host, p, levels) {
        if food > 0 {
            hunger(host, p, food);
        }
        return true;
    }
    if cooled(p.uuid, "drill_xp", Duration::from_secs(2)) {
        host.action_bar(p.uuid, Text::literal("Needs experience or VEXP"));
    }
    false
}

/// Whether she has a food point to give, saturation counted.
fn fed(host: &mut dyn ServerHost, p: &Caster) -> bool {
    if p.game_mode == 1 || p.free {
        return true;
    }
    let fed = host.player(p.uuid).and_then(|e| e.food(host)).is_some_and(|f| f.level as f32 + f.saturation >= 1.0);
    if !fed && cooled(p.uuid, "drill_food", Duration::from_secs(2)) {
        host.action_bar(p.uuid, Text::literal("Too hungry to throw the drill"));
    }
    fed
}

/// The use key: true when it was thrown, false when it is to be held out.
pub fn used(host: &mut dyn ServerHost, p: &Caster) -> bool {
    if STATE.lock().is_ok_and(|s| s.slams.contains_key(&p.uuid)) {
        return true;
    }
    if p.pitch < 30.0 {
        return false;
    }
    let from = eye(p);
    let to = from + angle(p.yaw, p.pitch) * 6.0;
    let hit = host
        .level(&p.dimension)
        .and_then(|l| l.clip(host, from.array(), to.array(), ClipBlock::Collider, ClipFluid::None))
        .filter(|h| !h.miss && !h.world_border && matches!(h.face, BlockFace::Up));
    let Some(hit) = hit else { return false };
    if !fed(host, p) || !cooled(p.uuid, "drill_throw", Duration::from_millis(2500)) || !pays(host, p, THROW_LEVELS, THROW_FOOD) {
        return true;
    }
    if let Ok(mut s) = STATE.lock() {
        s.slams.insert(p.uuid, Slam { entity: p.entity_id as u32, dimension: p.dimension.clone(), from, to: V3::from_array(hit.location), age: 0 });
    }
    sound(host, p, "minecraft:item.trident.throw", 0.6);
    true
}

/// A stab of it landed: that costs a little too.
pub fn stabbed(host: &mut dyn ServerHost, p: &Caster) {
    if p.game_mode != 1 && crate::gun::pay(host, p, BITE_LEVELS) {
        hunger(host, p, 1);
    }
}

fn noise(host: &mut dyn ServerHost, dimension: &str, at: V3, id: &str, pitch: f32) {
    if let Some(l) = host.level(dimension) {
        l.play_sound(host, id, at.array(), mod_api::SoundSource::Players, 1.0, pitch);
    }
}

fn shards(f: &mut Fire<'_>, at: V3, boost: f32) {
    for (ring, (pitch, tint)) in [(-8.0_f32, color::ORANGE), (-32.0, color::YELLOW), (-58.0, color::RED)].into_iter().enumerate() {
        for i in 0..14 {
            let way = angle(360.0 / 14.0 * i as f32 + 13.0 * ring as f32, pitch);
            let delay = 3 * ring as i32;
            let d = shot_full(form::MEDIUM, tint, 0.4, SHOT_DAMAGE * boost, delay, delay + 35, 0);
            f.shot(at + v3(0.0, 0.4, 0.0) + way * 0.4, way, 0.0, 0.5, 0.9, 0.03, V3::ZERO, d);
        }
    }
}

fn strike(host: &mut dyn ServerHost, s: &Slam) {
    let boost = pe_boost(host, s.entity);
    for (id, kind, b) in crate::bodies(host, &s.dimension) {
        let off = crate::middle(b) - s.to;
        if id == s.entity || kind.starts_with("alice_dolls:") || crate::own_pet(host, id, &kind, s.entity) || off.length() > THROW_REACH {
            continue;
        }
        let _ = host.hurt_in(&s.dimension, id, THROW_DAMAGE * boost, "minecraft:mob_attack", Some(s.entity));
        host.push_mob(&s.dimension, id, [0.0, 0.5, 0.0]);
    }
    crate::fire_now(&s.dimension, s.entity, |f| shards(f, s.to, boost));
    noise(host, &s.dimension, s.to, "minecraft:block.anvil.land", 0.6);
    noise(host, &s.dimension, s.to, "minecraft:entity.generic.explode", 1.3);
    puff(host, &s.dimension, "minecraft:poof", s.to + v3(0.0, 0.3, 0.0), 0.8, 0.08, 20);
}

/// Held out: what is before her is drilled.
fn drill(host: &mut dyn ServerHost, p: &Caster, now: u64) {
    let (from, way) = (eye(p), angle(p.yaw, p.pitch));
    if now % 5 == 0 {
        sound(host, p, "minecraft:block.grindstone.use", 1.6);
    }
    if now % BITE_TICKS != 0 || !pays(host, p, BITE_LEVELS, i32::from(now % (4 * BITE_TICKS) == 0)) {
        return;
    }
    let me = p.entity_id as u32;
    let mut reach = REACH;
    if let Some(wall) = host.level(&p.dimension).and_then(|l| l.clip(host, from.array(), (from + way * REACH).array(), ClipBlock::Collider, ClipFluid::None)).filter(|h| !h.miss) {
        reach = (V3::from_array(wall.location) - from).length().max(0.1);
    }
    let bitten: Vec<_> = crate::bodies(host, &p.dimension)
        .into_iter()
        .filter(|(id, kind, _)| *id != me && !kind.starts_with("alice_dolls:"))
        .filter(|(_, _, b)| crate::ray_box(from, way, reach, crate::grow(*b, 0.4)).is_some())
        .collect();
    let boost = if bitten.is_empty() { 1.0 } else { pe_boost(host, me) };
    for (id, _, b) in bitten {
        let _ = host.hurt_in(&p.dimension, id, BITE_DAMAGE * boost, "minecraft:mob_attack", Some(me));
        puff(host, &p.dimension, "minecraft:crit", crate::middle(b), 0.3, 0.2, 8);
    }
}

fn ground(host: &dyn ServerHost, dimension: &str, at: V3) -> f64 {
    host.level(dimension)
        .and_then(|l| l.clip(host, (at + v3(0.0, 2.5, 0.0)).array(), (at - v3(0.0, 5.0, 0.0)).array(), ClipBlock::Collider, ClipFluid::None))
        .filter(|h| !h.miss)
        .map_or(at.y, |h| h.location[1])
}

fn lava(f: &mut Fire<'_>, vents: &[(V3, i32)], boost: f32) {
    for (n, (at, delay)) in vents.iter().enumerate() {
        for k in 0..4 {
            let way = angle(360.0 * (n * 4 + k) as f32 * 0.382, -80.0 - 2.0 * k as f32);
            let speed = 0.45 + 0.2 * k as f64;
            let tint = if k % 2 == 0 { color::RED } else { color::ORANGE };
            let d = shot_full(form::LIGHT, tint, 0.45, LAVA_DAMAGE * boost, *delay, delay + 34, special::IGNITE);
            f.shot(*at + v3(0.0, 0.35, 0.0), way, 0.0, speed, speed, 0.0, gravity(-0.05), d);
        }
    }
}

/// Her spell (`signature` takes its price).
pub fn erupt(host: &mut dyn ServerHost, p: &Caster, boost: f32) {
    let feet = V3::from_array(p.position);
    let mut vents = Vec::new();
    for (far, n, delay) in RINGS {
        for i in 0..n {
            let at = feet + angle(p.yaw + 360.0 * i as f32 / n as f32, 0.0) * far;
            vents.push((v3(at.x, ground(host, &p.dimension, at), at.z), delay + 4));
        }
    }
    crate::fire_now(&p.dimension, p.entity_id as u32, |f| lava(f, &vents, boost));
    if let Ok(mut s) = STATE.lock() {
        let now = s.now;
        s.vents.extend(vents.into_iter().map(|(at, delay)| Vent { dimension: p.dimension.clone(), at, when: now + delay as u64 }));
    }
}

/// Each server tick.
pub fn tick(host: &mut dyn ServerHost, drawn: &mut Vec<(String, Drawn)>) {
    let Ok((now, slams, due)) = STATE.lock().map(|mut s| {
        s.now += 1;
        let now = s.now;
        let (due, wait) = std::mem::take(&mut s.vents).into_iter().partition::<Vec<_>, _>(|v| now >= v.when);
        s.vents = wait;
        (now, std::mem::take(&mut s.slams), due)
    }) else {
        return;
    };
    for (n, v) in due.iter().enumerate() {
        puff(host, &v.dimension, "minecraft:lava", v.at + v3(0.0, 0.2, 0.0), 0.2, 0.0, 6);
        puff(host, &v.dimension, "minecraft:flame", v.at + v3(0.0, 0.3, 0.0), 0.2, 0.08, 8);
        if n % 5 == 0 {
            noise(host, &v.dimension, v.at, "minecraft:entity.blaze.shoot", 0.5);
        }
    }
    let casters = host.casters();
    for p in casters.iter().filter(|p| p.health > 0.0 && !slams.contains_key(&p.uuid)) {
        let using = host.entity(p.entity_id as u32).and_then(|e| host.living(e)).filter(|l| l.item_use_remaining(host).is_some_and(|r| r > 0)).and_then(|l| l.used_item_hand(host));
        let Some(hand) = using else { continue };
        if (ItemPlace::PlayerHand { player: p.uuid, hand }).stack(host).is_none_or(|s| crate::moved::id(host, &s) != DRILL || crate::endure::spent(host, &s)) {
            continue;
        }
        let paid = crate::gun::paid();
        drill(host, p, now);
        if crate::gun::paid() != paid && now % (4 * BITE_TICKS) == 0 {
            crate::endure::wear(host, p, hand);
        }
        let way = angle(p.yaw, p.pitch);
        let side = angle(p.yaw + if hand == Hand::Main { 90.0 } else { -90.0 }, 0.0);
        let at = eye(p) - v3(0.0, 0.3, 0.0) + side * 0.25 + way * 1.7;
        drawn.push((p.dimension.clone(), Drawn::Thing { what: Thing::Drill, owner: p.entity_id as u32, at, way }));
    }
    let mut kept = HashMap::new();
    for (uuid, mut s) in slams {
        if !casters.iter().any(|p| p.uuid == uuid && p.entity_id as u32 == s.entity) {
            continue;
        }
        s.age += 1;
        if s.age == FLIES {
            strike(host, &s);
        }
        if s.age < STUCK {
            let at = s.from.lerp(s.to + v3(0.0, 0.3, 0.0), f64::from(s.age.min(FLIES)) / f64::from(FLIES));
            drawn.push((s.dimension.clone(), Drawn::Thing { what: Thing::Drill, owner: s.entity, at, way: v3(0.0, -1.0, 0.0) }));
            kept.insert(uuid, s);
        }
    }
    if let Ok(mut s) = STATE.lock() {
        s.slams.extend(kept);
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
    use crate::vec::Rng;

    #[test]
    fn lava_goes_up_and_falls_back() {
        let (mut out, mut rng) = (Vec::new(), Rng::new(5));
        lava(&mut Fire { out: &mut out, rng: &mut rng }, &[(V3::ZERO, 4), (v3(3.0, 0.0, 0.0), 16)], 1.0);
        assert_eq!(out.len(), 8);
        for mut s in out {
            let (mut top, from) = (0.0_f64, s.pos);
            while s.step() {
                top = top.max(s.pos.y);
            }
            assert!((1.0..16.0).contains(&top), "{top}");
            assert!(s.pos.y < top - 1.0, "it falls back: {} of {top}", s.pos.y);
            assert!(v3(s.pos.x - from.x, 0.0, s.pos.z - from.z).length() < 6.0);
        }
    }

    #[test]
    fn shards_burst_up_all_around() {
        let (mut out, mut rng) = (Vec::new(), Rng::new(5));
        shards(&mut Fire { out: &mut out, rng: &mut rng }, V3::ZERO, 1.0);
        assert_eq!(out.len(), 42);
        assert!(out.iter().all(|s| s.motion.y > 0.0));
    }
}
