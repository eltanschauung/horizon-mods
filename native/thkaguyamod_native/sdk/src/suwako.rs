//! Suwako's Iron Ring, thrown with the attack key and back by itself as a boomerang, or firing a
//! ring of danmaku with the use key; and the great stone frog her spell drops in front of her.

use std::collections::HashMap;
use std::sync::{LazyLock, Mutex};
use std::time::Duration;

use mod_api::{ClipBlock, ClipFluid, Hand, ItemPlace, ServerHost, Text};

use crate::items::{color, cooled, sound};
use crate::props::{Drawn, Thing, puff};
use crate::sdk::{Caster, SpellHost};
use crate::seiga::pe_boost;
use crate::shot::{form, shot_full};
use crate::vec::{V3, angle, v3};

pub const RING: &str = "lunatic:suwako_iron_ring";
const DAMAGE: f32 = 9.0;
const SPEED: f64 = 1.4;
/// Ticks out before it turns.
const OUT: u32 = 13;
const RADIUS: f64 = 0.5;
const LEVELS: f32 = 0.05;
const SHOT_DAMAGE: f32 = 3.0;

/// The frog's: how high it starts, how far ahead, its damage, reach, and ticks it stands.
const HIGH: f64 = 9.0;
const AHEAD: f64 = 4.5;
const FROG_DAMAGE: f32 = 20.0;
const FROG_REACH: f64 = 3.4;
const STANDS: u32 = 100;

/// The ring's own shots.
static OURS: LazyLock<Mutex<std::collections::HashSet<u32>>> = LazyLock::new(Default::default);

/// Whether shot `id` is one of the ring's, which hit villagers and animals too, as the ring does.
pub fn hits_anything(id: u32) -> bool {
    OURS.lock().is_ok_and(|o| o.contains(&id))
}

struct Ring {
    entity: u32,
    dimension: String,
    at: V3,
    motion: V3,
    age: u32,
    back: bool,
    hit: Vec<u32>,
}

struct Frog {
    entity: u32,
    dimension: String,
    at: V3,
    ground: f64,
    way: V3,
    fall: f64,
    boost: f32,
    stood: u32,
}

#[derive(Default)]
struct State {
    rings: HashMap<u128, Ring>,
    frogs: Vec<Frog>,
}

static STATE: LazyLock<Mutex<State>> = LazyLock::new(Default::default);

fn hand(p: &Caster) -> V3 {
    V3::from_array(p.position) + v3(0.0, f64::from(p.eye_height) * 0.75, 0.0)
}

fn out(p: &Caster) -> bool {
    STATE.lock().is_ok_and(|s| s.rings.contains_key(&p.uuid))
}

fn pays(host: &mut dyn ServerHost, p: &Caster) -> bool {
    if p.game_mode == 1 {
        return true;
    }
    if crate::gun::pay(host, p, LEVELS) {
        crate::seiga::hunger(host, p, 1);
        return true;
    }
    if cooled(p.uuid, "suwako_xp", Duration::from_secs(2)) {
        host.action_bar(p.uuid, Text::literal("Needs experience or VEXP"));
    }
    false
}

/// The attack key: out it goes.
pub fn throw(host: &mut dyn ServerHost, p: &Caster) {
    if out(p) || !cooled(p.uuid, "ring_throw", Duration::from_millis(500)) || !pays(host, p) {
        return;
    }
    let way = angle(p.yaw, p.pitch);
    let at = V3::from_array(p.position) + v3(0.0, f64::from(p.eye_height) * 0.9, 0.0) + way * 0.6;
    if let Ok(mut s) = STATE.lock() {
        s.rings.insert(p.uuid, Ring { entity: p.entity_id as u32, dimension: p.dimension.clone(), at, motion: way * SPEED, age: 0, back: false, hit: Vec::new() });
    }
    sound(host, p, "minecraft:item.trident.throw", 1.3);
}

/// The use key: a ring of shots, all going where she looks.
pub fn shoot(host: &mut dyn ServerHost, p: &Caster) {
    if out(p) || !cooled(p.uuid, "ring_shoot", Duration::from_millis(700)) || !pays(host, p) {
        return;
    }
    let look = angle(p.yaw, p.pitch);
    let side = angle(p.yaw + 90.0, 0.0);
    let up = angle(p.yaw, p.pitch - 90.0);
    let from = V3::from_array(p.position) + v3(0.0, f64::from(p.eye_height), 0.0) + look * 0.8;
    let ids = crate::fire_now(&p.dimension, p.entity_id as u32, |f| {
        for i in 0..12 {
            let (sin, cos) = (std::f64::consts::TAU * f64::from(i) / 12.0).sin_cos();
            let off = side * (cos * 0.9) + up * (sin * 0.9);
            // It opens a little as it goes.
            let way = (look + off * 0.05).normalize();
            let d = shot_full(form::CIRCLE, if i % 2 == 0 { color::YELLOW } else { color::GREEN }, 0.3, SHOT_DAMAGE, 0, 50, 0);
            f.shot(from + off, way, 0.0, 0.9, 1.5, 0.05, V3::ZERO, d);
        }
    });
    if let Ok(mut o) = OURS.lock() {
        if o.len() > 4096 {
            o.clear();
        }
        o.extend(ids);
    }
    sound(host, p, "minecraft:block.bell.use", 1.8);
}

pub fn noise(host: &mut dyn ServerHost, dimension: &str, at: V3, id: &str, loud: f32, pitch: f32) {
    if let Some(l) = host.level(dimension) {
        l.play_sound(host, id, at.array(), mod_api::SoundSource::Players, loud, pitch);
    }
}

/// Where a block stops something going from `at` to `to`.
pub fn stopped(host: &dyn ServerHost, dimension: &str, at: V3, to: V3) -> Option<V3> {
    host.level(dimension)
        .and_then(|l| l.clip(host, at.array(), to.array(), ClipBlock::Collider, ClipFluid::None))
        .filter(|h| !h.miss && !h.world_border)
        .map(|h| V3::from_array(h.location))
}

/// One tick of a ring's flight; true once it is in her hand again.
fn fly(host: &mut dyn ServerHost, p: &Caster, r: &mut Ring) -> bool {
    r.age += 1;
    let home = hand(p) - r.at;
    if r.back {
        let d = home.length();
        if d <= SPEED || r.age > 200 {
            return true;
        }
        r.motion = home * (SPEED * 1.15 / d);
    } else if r.age >= OUT {
        turn_back(r);
        return false;
    }
    let far = r.motion.length();
    let way = r.motion * (1.0 / far.max(1e-6));
    let mut reach = far;
    // Out, a wall turns it; back, nothing keeps it.
    if !r.back && let Some(wall) = stopped(host, &r.dimension, r.at, r.at + r.motion) {
        reach = (wall - r.at).length();
        noise(host, &r.dimension, wall, "minecraft:block.anvil.place", 0.5, 1.8);
        turn_back(r);
    }
    let struck: Vec<u32> = crate::bodies(host, &r.dimension)
        .into_iter()
        .filter(|(id, kind, _)| *id != r.entity && !kind.starts_with("alice_dolls:") && !r.hit.contains(id))
        .filter(|(_, _, b)| crate::ray_box(r.at, way, reach.max(1e-6), crate::grow(*b, RADIUS)).is_some())
        .map(|b| b.0)
        .collect();
    for id in struck {
        r.hit.push(id);
        let harm = DAMAGE * pe_boost(host, r.entity);
        let _ = host.hurt_in(&r.dimension, id, harm, "minecraft:mob_attack", Some(r.entity));
        noise(host, &r.dimension, r.at, "minecraft:block.chain.hit", 0.8, 1.4);
    }
    r.at = r.at + way * (reach - 0.05).max(0.0);
    false
}

/// It may strike everything once more on its way back.
fn turn_back(r: &mut Ring) {
    r.back = true;
    r.hit.clear();
}

/// Her spell (`signature` takes its price).
pub fn drop_frog(host: &mut dyn ServerHost, p: &Caster, boost: f32) {
    let way = angle(p.yaw, 0.0);
    let feet = V3::from_array(p.position);
    // Not through a wall between her and there.
    let chest = feet + v3(0.0, 1.0, 0.0);
    let there = stopped(host, &p.dimension, chest, chest + way * AHEAD).map_or(chest + way * AHEAD, |w| w - way * 0.5);
    let ground = stopped(host, &p.dimension, there + v3(0.0, 0.5, 0.0), there - v3(0.0, 9.0, 0.0)).map_or(feet.y, |h| h.y);
    let base = v3(there.x, ground + 0.1, there.z);
    let top = stopped(host, &p.dimension, base, base + v3(0.0, HIGH, 0.0)).map_or(base.y + HIGH, |h| h.y);
    if let Ok(mut s) = STATE.lock() {
        s.frogs.push(Frog { entity: p.entity_id as u32, dimension: p.dimension.clone(), at: v3(base.x, top, base.z), ground, way, fall: 0.1, boost, stood: 0 });
    }
}

fn land(host: &mut dyn ServerHost, f: &Frog) {
    let at = v3(f.at.x, f.ground, f.at.z);
    for (id, kind, b) in crate::bodies(host, &f.dimension) {
        let to = v3((b[0][0] + b[1][0]) * 0.5 - at.x, 0.0, (b[0][2] + b[1][2]) * 0.5 - at.z);
        if id == f.entity || kind.starts_with("alice_dolls:") || crate::own_pet(host, id, &kind, f.entity) || to.length() > FROG_REACH || b[1][1] < at.y - 1.0 || b[0][1] > at.y + 3.5 {
            continue;
        }
        let _ = host.hurt_in(&f.dimension, id, FROG_DAMAGE * f.boost, "minecraft:mob_attack", Some(f.entity));
        let out = if to.length() > 1e-6 { to.normalize() } else { f.way };
        host.push_mob(&f.dimension, id, [out.x * 0.7, 0.45, out.z * 0.7]);
    }
    noise(host, &f.dimension, at, "minecraft:block.anvil.land", 1.0, 0.5);
    noise(host, &f.dimension, at, "minecraft:entity.frog.ambient", 1.5, 0.5);
    puff(host, &f.dimension, "minecraft:poof", at + v3(0.0, 0.2, 0.0), 1.8, 0.05, 40);
}

/// Each server tick.
pub fn tick(host: &mut dyn ServerHost, drawn: &mut Vec<(String, Drawn)>) {
    let Ok(State { rings, frogs }) = STATE.lock().map(|mut s| std::mem::take(&mut *s)) else { return };
    if rings.is_empty() && frogs.is_empty() {
        return;
    }
    let casters = host.casters();
    let mut kept = State::default();
    for (uuid, mut r) in rings {
        let Some(p) = casters.iter().find(|p| p.uuid == uuid && p.entity_id as u32 == r.entity && p.dimension == r.dimension && p.health > 0.0) else { continue };
        let holds = (ItemPlace::PlayerHand { player: uuid, hand: Hand::Main }).stack(host).is_some_and(|s| crate::moved::id(host, &s) == RING);
        if !holds && !r.back {
            turn_back(&mut r);
        }
        if fly(host, p, &mut r) {
            sound(host, p, "minecraft:item.trident.return", 1.4);
            continue;
        }
        drawn.push((r.dimension.clone(), Drawn::Thing { what: Thing::Ring, owner: r.entity, at: r.at, way: r.motion }));
        kept.rings.insert(uuid, r);
    }
    for mut f in frogs {
        if f.at.y > f.ground {
            f.fall += 0.12;
            f.at.y = (f.at.y - f.fall).max(f.ground);
            if f.at.y <= f.ground {
                land(host, &f);
            }
        } else {
            f.stood += 1;
        }
        if f.stood < STANDS {
            drawn.push((f.dimension.clone(), Drawn::Thing { what: Thing::Frog, owner: f.entity, at: f.at, way: f.way }));
            kept.frogs.push(f);
        }
    }
    if let Ok(mut s) = STATE.lock() {
        s.rings.extend(kept.rings);
        s.frogs.extend(kept.frogs);
    }
}

pub fn forget() {
    if let Ok(mut s) = STATE.lock() {
        *s = State::default();
    }
}
