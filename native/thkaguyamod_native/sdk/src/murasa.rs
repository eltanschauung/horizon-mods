//! Murasa's Anchor (after Suika's gourd flail, but heavier): the attack key throws it, out to the
//! end of its chain, and calls it back. It bites into whatever block it meets. Use pulls her to it,
//! faster in water and faster still when it holds a wall or a ceiling. It hits harder in water, and
//! slows whoever carries it in hand (`items::carried`). While it is thrown its weight steadies her:
//! she takes a little less harm, and no blow moves her.

use std::collections::{HashMap, HashSet};
use std::sync::{LazyLock, Mutex};
use std::time::{Duration, Instant};

use mod_api::{BlockFace, ClipBlock, ClipFluid, Hand, ItemPlace, ServerHost, Text};

use crate::items::{cooled, sound};
use crate::props::Drawn;
use crate::sdk::{Caster, SpellHost};
use crate::seiga::pe_boost;
use crate::vec::{V3, angle, v3};

pub const ANCHOR: &str = "lunatic:murasa_anchor";
/// The gourd does 16.
const DAMAGE: f32 = 20.0;
const WET: f32 = 1.4;
/// Experience a throw costs, in levels (VEXP pays it at double).
const LEVELS: f32 = 0.1;
const CHAIN: f64 = 24.0;
/// On her while she is pulled: Gensokyo Flight then leaves her speed alone.
const HAULED_TAG: &str = "gensokyo_flight.hauled";
/// Left behind farther than this, it comes back by itself.
const LOST: f64 = 40.0;
/// Blocks a tick on its way out: it is heavy.
const SPEED: f64 = 1.0;
/// How much it sinks a tick on the way: under half a block by the end of its chain.
const SINK: f64 = 0.0014;
const BACK: f64 = 1.9;
const RADIUS: f64 = 0.45;
/// Ticks between throws, and after one that hit something or pulled her along.
const RECHARGE: u64 = 80;
const SOONER: u64 = 40;
/// Blocks a tick she is pulled, and what water and a wall make of it.
const PULL: f64 = 0.9;
const PULL_WET: f64 = 1.5;
const PULL_WALL: f64 = 1.5;
const PULL_MOST: f64 = 2.0;
const NEAR: f64 = 1.7;
/// Exhaustion a block of being pulled costs: a twentieth of a food point, saturation first.
const PULL_EXHAUSTION: f64 = 0.2;
/// A held attack key swings again and again: only a swing after a rest is a click.
const REST: Duration = Duration::from_millis(280);

#[derive(Clone, Copy, Debug, PartialEq)]
enum Phase {
    Thrown,
    Falling,
    Held { wall: bool },
    Back,
}

#[derive(Clone, Copy, Debug)]
struct Pull {
    ticks: u32,
    best: f64,
    stuck: u32,
}

struct Anchor {
    entity: u32,
    dimension: String,
    at: V3,
    motion: V3,
    /// The way it points.
    way: V3,
    phase: Phase,
    block: [i32; 3],
    age: u32,
    since: u64,
    hit: bool,
    pull: Option<Pull>,
}

/// What she takes of a hit with the anchor out.
const STEADY: f32 = 0.95;
const KNOCKBACK: &str = "minecraft:knockback_resistance";
const KNOCKBACK_ID: &str = "thkaguyamod:murasa_anchor";

#[derive(Default)]
struct State {
    /// Entities whose anchor is thrown.
    steady: HashSet<u32>,
    now: u64,
    hauled: HashSet<u128>,
    out: HashMap<u128, Anchor>,
    ready: HashMap<u128, u64>,
    swung: HashMap<u128, Instant>,
}

static STATE: LazyLock<Mutex<State>> = LazyLock::new(Default::default);

/// How fast she goes to it.
pub fn pull_speed(wet: bool, wall: bool) -> f64 {
    (PULL * if wet { PULL_WET } else { 1.0 } * if wall { PULL_WALL } else { 1.0 }).min(PULL_MOST)
}

pub fn damage(wet: bool) -> f32 {
    if wet { DAMAGE * WET } else { DAMAGE }
}

fn hand(p: &Caster) -> V3 {
    V3::from_array(p.position) + v3(0.0, f64::from(p.eye_height) * 0.7, 0.0)
}

fn holds(host: &mut dyn ServerHost, p: &Caster) -> bool {
    (ItemPlace::PlayerHand { player: p.uuid, hand: Hand::Main }).stack(host).is_some_and(|s| crate::moved::id(host, &s) == ANCHOR)
}

fn wet(host: &dyn ServerHost, id: u32) -> bool {
    host.entity(id).and_then(|e| e.is_in_water(host)) == Some(true)
}

/// The attack key: out it goes, or back it comes.
pub fn swing(host: &mut dyn ServerHost, p: &Caster) {
    let ready = {
        let Ok(mut s) = STATE.lock() else { return };
        let now = Instant::now();
        let click = s.swung.insert(p.uuid, now).is_none_or(|t| now.duration_since(t) > REST);
        if !click {
            return;
        }
        if let Some(a) = s.out.get_mut(&p.uuid) {
            a.pull = None;
            let first = a.phase != Phase::Back;
            a.phase = Phase::Back;
            drop(s);
            if first {
                sound(host, p, "minecraft:block.chain.break", 0.8);
            }
            return;
        }
        p.rested || s.ready.get(&p.uuid).is_none_or(|r| s.now >= *r)
    };
    if !ready {
        return;
    }
    if p.game_mode != 1 && !crate::gun::pay(host, p, LEVELS) {
        if cooled(p.uuid, "anchor_xp", Duration::from_secs(2)) {
            host.action_bar(p.uuid, Text::literal("Needs experience or VEXP"));
        }
        return;
    }
    let way = angle(p.yaw, p.pitch);
    let at = V3::from_array(p.position) + v3(0.0, f64::from(p.eye_height), 0.0) + way * 0.6;
    if let Ok(mut s) = STATE.lock() {
        let since = s.now;
        s.ready.insert(p.uuid, since + RECHARGE);
        s.out.insert(p.uuid, Anchor {
            entity: p.entity_id as u32,
            dimension: p.dimension.clone(),
            at,
            motion: way * SPEED,
            way,
            phase: Phase::Thrown,
            block: [0; 3],
            age: 0,
            since,
            hit: false,
            pull: None,
        });
    }
    sound(host, p, "minecraft:item.trident.throw", 0.6);
}

/// Use: it pulls her to it, as soon as it holds.
pub fn rappel(host: &mut dyn ServerHost, p: &Caster) {
    let said = {
        let Ok(mut s) = STATE.lock() else { return };
        match s.out.get_mut(&p.uuid) {
            Some(a) if a.phase == Phase::Back || a.pull.is_some() => return,
            Some(a) => {
                a.pull = Some(Pull { ticks: 0, best: f64::MAX, stuck: 0 });
                None
            }
            None => Some("Attack throws the anchor; use pulls you to it"),
        }
    };
    match said {
        Some(text) => {
            if cooled(p.uuid, "anchor_how", Duration::from_secs(2)) {
                host.action_bar(p.uuid, Text::literal(text));
            }
        }
        None => sound(host, p, "minecraft:block.chain.place", 0.7),
    }
}

/// What a flying or falling anchor meets on its way this tick.
fn travel(host: &mut dyn ServerHost, a: &mut Anchor, boost: f32) {
    let to = a.at + a.motion;
    let far = a.motion.length();
    if far < 1e-6 {
        return;
    }
    let dir = a.motion * (1.0 / far);
    let block = host.level(&a.dimension).and_then(|l| {
        // Its nose goes ahead of it, so it bites before it is inside.
        l.clip(host, a.at.array(), (to + dir * 0.25).array(), ClipBlock::Collider, ClipFluid::None)
            .filter(|h| !h.miss && !h.world_border)
    });
    let reach = block.as_ref().map_or(far, |h| (V3::from_array(h.location) - a.at).length().min(far));
    if !a.hit {
        let victim = crate::bodies(host, &a.dimension)
            .into_iter()
            .filter(|(id, kind, _)| *id != a.entity && !kind.starts_with("alice_dolls:"))
            .filter_map(|(id, _, b)| Some((crate::ray_box(a.at, dir, reach.max(1e-6), crate::grow(b, RADIUS))?, id)))
            .min_by(|x, y| x.0.total_cmp(&y.0));
        if let Some((d, id)) = victim {
            a.hit = true;
            a.at = a.at + dir * d;
            a.motion = V3::ZERO;
            a.phase = Phase::Falling;
            let harm = damage(wet(host, id) || wet(host, a.entity)) * boost;
            let _ = host.hurt_in(&a.dimension, id, harm, "minecraft:mob_attack", Some(a.entity));
            host.push_mob(&a.dimension, id, [dir.x * 0.6, 0.3, dir.z * 0.6]);
            ring(host, a, "minecraft:block.anvil.land", 0.9);
            return;
        }
    }
    let Some(h) = block else {
        a.at = to;
        return;
    };
    let side = !matches!(h.face, BlockFace::Up);
    a.at = V3::from_array(h.location);
    a.motion = V3::ZERO;
    a.block = h.block;
    a.phase = Phase::Held { wall: side };
    ring(host, a, "minecraft:block.chain.hit", 0.6);
}

fn ring(host: &mut dyn ServerHost, a: &Anchor, id: &str, pitch: f32) {
    if let Some(l) = host.level(&a.dimension) {
        l.play_sound(host, id, a.at.array(), mod_api::SoundSource::Players, 0.8, pitch);
    }
}

/// Exhaustion for coming from `best` blocks away to `d`: none for the first look, or for getting no
/// nearer.
fn toll(best: f64, d: f64) -> f32 {
    if best == f64::MAX { 0.0 } else { ((best - d).max(0.0) * PULL_EXHAUSTION) as f32 }
}

/// Whether the pull goes on, `d` blocks from it: not once she is there, or gets no nearer.
fn goes_on(p: &mut Pull, d: f64) -> bool {
    p.ticks += 1;
    if d < p.best - 0.05 {
        p.best = d;
        p.stuck = 0;
    } else {
        p.stuck += 1;
    }
    d > NEAR && p.stuck < 10 && p.ticks < 100
}

fn haul(host: &mut dyn ServerHost, p: &Caster, a: &mut Anchor) {
    let Phase::Held { wall } = a.phase else { return };
    let Some(pull) = a.pull.as_mut() else { return };
    let Some(player) = host.player(p.uuid) else { return };
    let to = a.at - (V3::from_array(p.position) + v3(0.0, f64::from(p.eye_height) * 0.5, 0.0));
    let d = to.length();
    let e = player.entity();
    let _ = e.reset_fall_distance(host);
    let before = pull.best;
    let on = goes_on(pull, d);
    let cost = toll(before, pull.best.min(before));
    if cost > 0.0 && !p.free {
        let _ = player.add_exhaustion(host, cost);
    }
    if p.sneaking || !on {
        a.pull = None;
        a.phase = Phase::Back;
        // A little hop, so she gets over the edge it held.
        if !p.sneaking {
            let on = if d > 1e-6 { to * (0.25 / d) } else { V3::ZERO };
            let _ = player.set_velocity(host, [on.x, if wall { 0.42 } else { 0.1 }, on.z]);
        }
        return;
    }
    let speed = pull_speed(e.is_in_water(host) == Some(true), wall).min(d);
    let _ = player.set_velocity(host, (to * (speed / d)).array());
}

/// Each server tick.
pub fn tick(host: &mut dyn ServerHost, drawn: &mut Vec<(String, Drawn)>) {
    let (now, out) = {
        let Ok(mut s) = STATE.lock() else { return };
        s.now += 1;
        let now = s.now;
        s.ready.retain(|_, r| now < *r);
        s.swung.retain(|_, t| t.elapsed() < Duration::from_secs(5));
        (now, std::mem::take(&mut s.out))
    };
    let casters = if out.is_empty() && now % 20 != 0 { Vec::new() } else { host.casters() };
    for (uuid, mut a) in out {
        // Gone, dead, reborn or in another world: so is the anchor.
        let Some(p) = casters.iter().find(|p| p.uuid == uuid && p.entity_id as u32 == a.entity && p.dimension == a.dimension && p.health > 0.0) else {
            continue;
        };
        a.age += 1;
        let from = hand(p);
        let far = (a.at - from).length();
        if !holds(host, p) || far > LOST {
            a.phase = Phase::Back;
            a.pull = None;
        }
        match a.phase {
            Phase::Thrown | Phase::Falling => {
                if a.phase == Phase::Thrown && far >= CHAIN {
                    a.phase = Phase::Falling;
                    a.motion = V3::ZERO;
                    ring(host, &a, "minecraft:block.chain.step", 0.7);
                }
                a.motion.y -= if a.phase == Phase::Thrown { SINK } else { 0.06 };
                a.motion.y = a.motion.y.max(-1.5);
                let boost = if a.hit { 1.0 } else { boost_once(host, &a) };
                travel(host, &mut a, boost);
                if a.age > 200 && a.phase == Phase::Falling {
                    a.phase = Phase::Back;
                }
            }
            Phase::Held { .. } => {
                // What it held is gone.
                if a.age % 5 == 0
                    && let Some(l) = host.level(&a.dimension)
                    && crate::sdk::block_id(host, l, a.block).is_none_or(|b| crate::passable(&b))
                {
                    a.phase = Phase::Falling;
                }
                let pulled = a.pull.is_some();
                haul(host, p, &mut a);
                if (pulled || a.hit)
                    && let Ok(mut s) = STATE.lock()
                    && let Some(r) = s.ready.get_mut(&uuid)
                {
                    *r = (*r).min(a.since + SOONER);
                }
            }
            Phase::Back => {
                let to = from - a.at;
                let d = to.length();
                if d <= BACK {
                    if a.hit && let Ok(mut s) = STATE.lock() && let Some(r) = s.ready.get_mut(&uuid) {
                        *r = (*r).min((a.since + SOONER).max(now));
                    }
                    continue;
                }
                a.at = a.at + to * (BACK / d);
            }
        }
        drawn.push((a.dimension.clone(), Drawn::Anchor { owner: a.entity, at: a.at, way: a.way }));
        if let Ok(mut s) = STATE.lock() {
            s.out.insert(uuid, a);
        }
    }
    mark(host);
    steady(host, now);
}

/// Every few ticks: whose anchor is thrown: nothing knocks them back.
fn steady(host: &mut dyn ServerHost, now: u64) {
    if now % 4 != 0 {
        return;
    }
    let mut on = HashSet::new();
    for p in host.casters() {
        if p.health > 0.0 && STATE.lock().is_ok_and(|s| s.out.contains_key(&p.uuid)) {
            on.insert(p.entity_id as u32);
        }
    }
    let was = STATE.lock().map(|mut s| std::mem::replace(&mut s.steady, on.clone())).unwrap_or_default();
    let Some(id) = mod_api::Identifier::parse_namespaced(KNOCKBACK_ID) else { return };
    for e in on.symmetric_difference(&was) {
        let Some(living) = host.entity(*e).and_then(|e| host.living(e)) else { continue };
        if on.contains(e) {
            let m = mod_api::AttributeModifier::new(id.clone(), 1.0, mod_api::AttributeOperation::AddValue);
            let _ = living.replace_attribute_modifier(host, KNOCKBACK, m, mod_api::ModifierLifetime::Transient);
        } else {
            let _ = living.remove_attribute_modifier(host, KNOCKBACK, &id);
        }
    }
}

/// What `entity` takes of `amount`.
pub fn braced(entity: u32, amount: f32) -> f32 {
    if STATE.lock().is_ok_and(|s| s.steady.contains(&entity)) { amount * STEADY } else { amount }
}

/// Tags those being pulled, and clears it from those no longer. Once a second it also clears one a
/// restart left on somebody.
fn mark(host: &mut dyn ServerHost) {
    let (pulled, was, sweep) = {
        let Ok(mut s) = STATE.lock() else { return };
        let pulled: HashSet<u128> = s
            .out
            .iter()
            .filter(|(_, a)| a.pull.is_some() && matches!(a.phase, Phase::Held { .. }))
            .map(|(u, _)| *u)
            .collect();
        let was = std::mem::replace(&mut s.hauled, pulled.clone());
        (pulled, was, s.now % 20 == 0)
    };
    if sweep {
        for p in host.casters() {
            if !pulled.contains(&p.uuid)
                && crate::seiga::has_tag(host, p.entity_id as u32, HAULED_TAG)
                && let Some(player) = host.player(p.uuid)
            {
                let _ = player.entity().remove_tag(host, HAULED_TAG);
            }
        }
    }
    for uuid in pulled.symmetric_difference(&was) {
        let Some(player) = host.player(*uuid) else { continue };
        let _ = if pulled.contains(uuid) {
            player.entity().add_tag(host, HAULED_TAG)
        } else {
            player.entity().remove_tag(host, HAULED_TAG)
        };
    }
}

/// The heart's bonus, asked for only when the throw is about to hit something.
fn boost_once(host: &mut dyn ServerHost, a: &Anchor) -> f32 {
    let far = a.motion.length();
    if far < 1e-6 {
        return 1.0;
    }
    let dir = a.motion * (1.0 / far);
    let near = crate::bodies(host, &a.dimension)
        .into_iter()
        .any(|(id, kind, b)| id != a.entity && !kind.starts_with("alice_dolls:") && crate::ray_box(a.at, dir, far, crate::grow(b, RADIUS)).is_some());
    if near { pe_boost(host, a.entity) } else { 1.0 }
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
    fn a_pull_is_paid_by_the_block() {
        let mut p = Pull { ticks: 0, best: f64::MAX, stuck: 0 };
        let mut paid = 0.0;
        for d in [20.0, 15.0, 15.0, 10.0, 11.0, 1.0] {
            let before = p.best;
            goes_on(&mut p, d);
            paid += toll(before, p.best);
        }
        assert!((paid - 19.0 * PULL_EXHAUSTION as f32).abs() < 1e-4, "{paid}");
    }

    #[test]
    fn it_comes_out_slowly_and_still_flies_straight() {
        let ticks = CHAIN / SPEED;
        assert!(SPEED < BACK && ticks > 20.0);
        assert!(0.5 * SINK * ticks * ticks < 0.5);
    }

    #[test]
    fn the_anchor_takes_a_twentieth_off() {
        STATE.lock().unwrap().steady.insert(900_001);
        assert!((braced(900_001, 20.0) - 19.0).abs() < 1e-4);
        assert_eq!(braced(900_002, 20.0), 20.0);
        STATE.lock().unwrap().steady.remove(&900_001);
    }

    #[test]
    fn water_and_walls_pull_faster() {
        assert!(pull_speed(true, false) > pull_speed(false, false));
        assert!(pull_speed(false, true) > pull_speed(false, false));
        assert!(pull_speed(true, true) > pull_speed(true, false));
        assert!(pull_speed(true, true) <= PULL_MOST);
    }

    #[test]
    fn it_hits_harder_than_the_gourd_and_more_in_water() {
        assert!(damage(false) > 18.0);
        assert!(damage(true) > damage(false));
    }

    #[test]
    fn a_pull_ends_there_or_when_stuck() {
        let mut p = Pull { ticks: 0, best: f64::MAX, stuck: 0 };
        for d in [10.0, 8.0, 6.0, 4.0, 2.0] {
            assert!(goes_on(&mut p, d));
        }
        assert!(!goes_on(&mut p, 1.0));
        let mut p = Pull { ticks: 0, best: f64::MAX, stuck: 0 };
        assert_eq!((0..50).take_while(|_| goes_on(&mut p, 5.0)).count(), 10);
    }
}
