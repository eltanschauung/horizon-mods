//! Sakuya's knives and her stopped time.
//!
//! The Throwing Knives are a bundle of eight that never runs out for long: each comes back by itself
//! a moment after it is thrown. Use draws one back like a small trident, and it is thrown as the key
//! is let go; it goes wherever its thrower looks for as long as it flies. The attack key throws four at once in a spread, which fly straight.
//!
//! Time Stop (Lunatic's Magic page asks for it with [`TIME_TAG`]): every mob near her stands still
//! where it is, in the air too, for five seconds, and so does all danmaku but hers: ours, other mods'
//! ([`crate::foreign`]) and Touhou Mobs', which sees [`HALTS_TAG`] on her. A mob held carries [`HELD_TAG`], so one unloaded
//! or saved meanwhile is let go as it comes back.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{LazyLock, Mutex};
use std::time::{Duration, Instant};

use mod_api::{Hand, HostTransaction, ItemPlace, ItemStack, ServerHost, Text};

use crate::items::{color, cooled, sound};
use crate::sdk::{Caster, SpellHost};
use crate::seiga::{has_tag, hunger, pay_levels};
use crate::shot::{Shot, form, shot_full};
use crate::vec::{V3, angle, v3};

pub const KNIVES: &str = "lunatic:throwing_knives";
/// How many it holds; the item's `max_damage` is one more, so it never breaks.
pub const HOLDS: u32 = 8;
const SPREAD: u32 = 4;
const RELOAD: Duration = Duration::from_millis(1500);
/// Experience a knife costs, in levels (VEXP pays it at double).
const LEVELS: f32 = 0.02;
/// The one thrown by aim, as soon as it can be and drawn all the way back, and each of a spread.
const DAMAGE: f32 = 7.0;
const FULL_DAMAGE: f32 = 8.0;
/// Ticks held until it is drawn all the way.
const FULL: i32 = 20;
const SPREAD_DAMAGE: f32 = 6.0;
const SPEED: f64 = 1.4;
/// Ticks one is drawn back before it can be thrown, and how long it stays in a block.
pub const DRAWN: i32 = 5;
const STUCK: i32 = 30;
/// How far a guided knife turns in a tick, and how long it flies.
const TURN: f64 = 24.0;
const FLIES: i32 = 100;

static GUIDED: LazyLock<Mutex<HashMap<u32, u32>>> = LazyLock::new(Default::default);
static THROWN: LazyLock<Mutex<HashMap<u128, Instant>>> = LazyLock::new(Default::default);

fn held(host: &mut dyn ServerHost, p: &Caster, hands: &[Hand]) -> Option<(Hand, ItemStack)> {
    hands.iter().copied().find_map(|hand| {
        let stack = (ItemPlace::PlayerHand { player: p.uuid, hand }).stack(host)?;
        (crate::moved::id(host, &stack) == KNIVES).then_some((hand, stack))
    })
}

/// Whether the item entity `id` is the bundle.
pub fn is_bundle(host: &dyn ServerHost, id: u32) -> bool {
    host.entity(id)
        .and_then(|e| host.item_entity(e))
        .and_then(|i| i.stack(host))
        .is_some_and(|s| crate::moved::id(host, &s) == KNIVES)
}

/// How many of `wanted` it throws with `gone` knives out.
pub fn throws(gone: u32, wanted: u32) -> u32 {
    HOLDS.saturating_sub(gone).min(wanted)
}

fn none_left(host: &mut dyn ServerHost, p: &Caster) {
    if cooled(p.uuid, "knives_out", Duration::from_secs(1)) {
        host.action_bar(p.uuid, Text::literal("No knives left: they come back one by one"));
    }
}

/// Whether there is one to draw back.
pub fn ready(host: &mut dyn ServerHost, p: &Caster) -> bool {
    let some = held(host, p, &[Hand::Main, Hand::Off]).is_some_and(|(_, s)| throws(s.damage(), 1) > 0);
    if !some {
        none_left(host, p);
    }
    some
}

/// A knife that struck a block stays in it for a moment, its point just inside.
pub fn stick(host: &mut dyn ServerHost, dimension: &str, s: &mut Shot) {
    if let Some(wall) = crate::suwako::stopped(host, dimension, s.prev, s.pos) {
        s.pos = wall;
    }
    s.angle = crate::rt::jnorm(s.motion);
    s.motion = V3::ZERO;
    s.accel = 0.0;
    s.gravity = V3::ZERO;
    s.end = s.count + STUCK;
    s.dirty = true;
    crate::suwako::noise(host, dimension, s.pos, "minecraft:item.trident.hit_ground", 0.5, 1.6);
}

/// One that is in a block already: it hurts nobody.
pub fn stuck(s: &Shot) -> bool {
    s.form == form::SILVER && s.speed() < 1e-6
}

/// What the aimed one does after `held` ticks.
fn aimed(held: i32) -> f32 {
    DAMAGE + (FULL_DAMAGE - DAMAGE) * (held.clamp(DRAWN, FULL) - DRAWN) as f32 / (FULL - DRAWN) as f32
}

/// Throws one that follows the thrower's eyes, drawn back for `held_for` ticks, or four in a spread.
pub fn throw(host: &mut dyn ServerHost, p: &Caster, spread: bool, held_for: i32) {
    let hands: &[Hand] = if spread { &[Hand::Main] } else { &[Hand::Main, Hand::Off] };
    let Some((hand, stack)) = held(host, p, hands) else { return };
    let n = throws(stack.damage(), if spread { SPREAD } else { 1 });
    if n == 0 {
        none_left(host, p);
        return;
    }
    let (what, wait) = if spread { ("knives_spread", 500) } else { ("knives_one", 200) };
    if !cooled(p.uuid, what, Duration::from_millis(wait)) {
        return;
    }
    if p.game_mode != 1 && !crate::gun::pay(host, p, LEVELS * n as f32) {
        if cooled(p.uuid, "knives_xp", Duration::from_secs(2)) {
            host.action_bar(p.uuid, Text::literal("Needs experience or VEXP"));
        }
        return;
    }
    let me = p.entity_id as u32;
    let look = angle(p.yaw, p.pitch);
    let from = V3::from_array(p.position) + v3(0.0, f64::from(p.eye_height), 0.0) + look * 0.8;
    let _enchants = crate::enchants::scope(host, p, KNIVES);
    let ids = crate::fire_now(&p.dimension, me, |f| {
        for i in 0..n {
            let aside = (i as f32 - (n - 1) as f32 / 2.0) * 7.0;
            let way = if spread { angle(p.yaw + aside, p.pitch) } else { look };
            let d = shot_full(form::SILVER, color::BLUE, 0.3, if spread { SPREAD_DAMAGE } else { aimed(held_for) }, 0, if spread { 50 } else { FLIES }, 0);
            f.shot(from, way, 0.0, SPEED, SPEED, 0.0, V3::ZERO, d);
        }
    });
    if !spread && let Ok(mut g) = GUIDED.lock() {
        if g.len() > 1024 {
            g.clear();
        }
        g.extend(ids.into_iter().map(|id| (id, me)));
    }
    sound(host, p, "minecraft:item.trident.throw", 1.6);
    if stack.damage() == 0 && let Ok(mut t) = THROWN.lock() {
        t.insert(p.uuid, Instant::now());
    }
    let place = ItemPlace::PlayerHand { player: p.uuid, hand };
    let _ = host.transaction(|host, tx| {
        if place.stack(host).as_ref() != Some(&stack) {
            return Err(());
        }
        place.edit(host, tx, |s| s.set_damage((stack.damage() + n).min(HOLDS))).then_some(()).ok_or(())
    });
}

/// From the inventory tick: a knife comes back now and then.
pub fn reload(host: &mut dyn ServerHost, slot: i32) {
    let Some(player) = host.players().acting_player() else { return };
    let place = ItemPlace::PlayerSlot { player: player.uuid(), slot };
    let Some(stack) = place.stack(host) else { return };
    if crate::moved::id(host, &stack) != KNIVES || stack.damage() == 0 {
        return;
    }
    let now = Instant::now();
    {
        let Ok(mut last) = THROWN.lock() else { return };
        let at = last.entry(player.uuid()).or_insert(now);
        if now.duration_since(*at) < RELOAD {
            return;
        }
        *at = now;
    }
    let _ = host.transaction(|host, tx| {
        place.edit(host, tx, |s| s.set_damage(stack.damage().saturating_sub(1))).then_some(()).ok_or(())
    });
}

/// The way a knife at `pos`, going `way`, turns to fly out along the line `eye` looks.
fn turned(pos: V3, way: V3, eye: V3, look: V3) -> V3 {
    let to = eye + look * ((pos - eye).length() + 4.0) - pos;
    if to.length() < 1e-6 {
        return way;
    }
    let want = to.normalize();
    let along = want.x * way.x + want.y * way.y + want.z * way.z;
    let most = TURN.to_radians();
    if along >= most.cos() {
        return want;
    }
    let mut across = want - way * along;
    if across.length() < 1e-6 {
        across = if way.y.abs() < 0.9 { v3(0.0, 1.0, 0.0) - way * way.y } else { v3(1.0, 0.0, 0.0) - way * way.x };
    }
    (way * most.cos() + across.normalize() * most.sin()).normalize()
}

/// Before the shots of a level move: her guided knives turn to where she looks.
pub fn guide(host: &dyn ServerHost, shots: &mut [Shot], dimension: &str) {
    let Ok(guided) = GUIDED.lock() else { return };
    if guided.is_empty() || !shots.iter().any(|s| guided.contains_key(&s.id)) {
        return;
    }
    let casters = host.casters();
    for s in shots {
        let Some(owner) = guided.get(&s.id) else { continue };
        let Some(p) = casters.iter().find(|p| p.entity_id as u32 == *owner && p.dimension == dimension) else { continue };
        let speed = s.speed();
        if speed < 1e-6 || s.count < 1 {
            continue;
        }
        let way = s.motion * (1.0 / speed);
        let eye = V3::from_array(p.position) + v3(0.0, f64::from(p.eye_height), 0.0);
        let new = turned(s.pos, way, eye, angle(p.yaw, p.pitch));
        if (new - way).length() > 0.002 {
            s.motion = new * speed;
            s.angle = new;
            s.dirty = true;
        }
    }
}

// ---- Time Stop ----

pub const TIME_TAG: &str = "thkaguyamod.sakuya_time";
const HELD_TAG: &str = "thkaguyamod.time_stopped";
/// On her while time is stopped.
const HALTS_TAG: &str = "thkaguyamod.time_halts";
const STOP_TICKS: u64 = 5 * 20;
const RECHARGE: u64 = 45 * 20;
pub const REACH: f64 = 16.0;
/// Two fifths of a level of experience (VEXP first, at double) and a food point.
const TIME_TENTHS: u32 = 8;
const TIME_LEVELS: f32 = 0.4;
const TIME_HUNGER: i32 = 8;

struct Stop {
    entity: u32,
    dimension: String,
    until: u64,
}

#[derive(Default)]
struct Time {
    now: u64,
    stops: HashMap<u128, Stop>,
    ready: HashMap<u128, u64>,
    /// Each mob held, and who holds it.
    held: HashMap<u32, u128>,
    /// Each of other mods' shots that hangs, who stopped it, and how it flew.
    still: HashMap<u32, (u128, [f64; 3])>,
    /// Came back into the world still held by a time that is over.
    lost: Vec<u32>,
}

static TIME: LazyLock<Mutex<Time>> = LazyLock::new(Default::default);
/// Whether anything is in [`Time::still`].
static HANGING: AtomicBool = AtomicBool::new(false);

/// Whether time is stopped for `id`: nothing it does harms anyone.
pub fn holds(id: i32) -> bool {
    id != 0 && TIME.lock().is_ok_and(|t| t.held.contains_key(&(id as u32)))
}

/// Whether the projectile `id` hangs: it neither moves nor ages nor hits. Asked of every projectile
/// each tick.
pub fn still(id: u32) -> bool {
    HANGING.load(Ordering::Relaxed) && TIME.lock().is_ok_and(|t| t.still.contains_key(&id))
}

/// Who has stopped the time in a level, and where they are.
pub fn halts(dimension: &str, players: &[Caster]) -> Vec<(u32, V3)> {
    let Ok(t) = TIME.lock() else { return Vec::new() };
    if t.stops.is_empty() {
        return Vec::new();
    }
    let of = |s: &Stop| players.iter().find(|p| p.entity_id as u32 == s.entity).map(|p| (s.entity, V3::from_array(p.position)));
    t.stops.values().filter(|s| s.dimension == dimension).filter_map(of).collect()
}

/// Other mods' danmaku near `p` hangs where it is. What a stopped mob fires all the same is gone at
/// once, or it would all come down together when the time runs again.
fn hang(host: &mut dyn ServerHost, p: &Caster, now: u64) {
    for b in crate::foreign::near(host, &p.dimension, V3::from_array(p.position), REACH, p.entity_id as u32) {
        let id = b.entity.id();
        let late = {
            let Ok(t) = TIME.lock() else { return };
            if t.still.contains_key(&id) {
                continue;
            }
            let began = t.stops.get(&p.uuid).map_or(now, |s| s.until - STOP_TICKS);
            now > began + 3 && b.owner.is_some_and(|o| t.held.contains_key(&o))
        };
        if late {
            let _ = b.entity.remove(host, mod_api::RemovalReason::Discarded);
        } else if b.entity.set_velocity(host, [0.0; 3])
            && let Ok(mut t) = TIME.lock()
        {
            t.still.insert(id, (p.uuid, b.motion.array()));
            HANGING.store(true, Ordering::Relaxed);
        }
    }
}

fn let_go(host: &mut dyn ServerHost, id: u32) {
    let Some(e) = host.entity(id) else { return };
    if let Some(mob) = host.mob(e) {
        let _ = mob.set_ai_paused(host, false);
    }
    let _ = e.remove_tag(host, HELD_TAG);
}

fn stop_time(host: &mut dyn ServerHost, p: &Caster) {
    let left = TIME.lock().ok().and_then(|t| t.ready.get(&p.uuid).filter(|r| !p.rested && t.now < **r).map(|r| r - t.now));
    if let Some(left) = left {
        host.action_bar(p.uuid, Text::literal(format!("Recharging: {}s", left.div_ceil(20))));
        return;
    }
    if !pay_levels(host, p, TIME_TENTHS, TIME_LEVELS) {
        host.action_bar(p.uuid, Text::literal("Needs experience or VEXP"));
        return;
    }
    if p.game_mode != 1 {
        hunger(host, p, TIME_HUNGER);
    }
    if let Ok(mut t) = TIME.lock() {
        let now = t.now;
        t.ready.retain(|_, r| now < *r);
        t.ready.insert(p.uuid, now + RECHARGE);
        t.stops.insert(p.uuid, Stop { entity: p.entity_id as u32, dimension: p.dimension.clone(), until: now + STOP_TICKS });
    }
    if let Some(e) = host.entity(p.entity_id as u32) {
        let _ = e.add_tag(host, HALTS_TAG);
    }
    sound(host, p, "minecraft:block.bell.use", 0.5);
    host.action_bar(p.uuid, Text::literal("Time stops for 5s"));
}

/// Each server tick.
pub fn tick(host: &mut dyn ServerHost) {
    let now = {
        let Ok(mut t) = TIME.lock() else { return };
        t.now += 1;
        t.now
    };
    let casters = host.casters();
    for p in &casters {
        let me = p.entity_id as u32;
        if has_tag(host, me, TIME_TAG) {
            if let Some(e) = host.entity(me) {
                let _ = e.remove_tag(host, TIME_TAG);
            }
            stop_time(host, p);
        }
    }
    let (done, runs, ended, stops) = {
        let Ok(mut t) = TIME.lock() else { return };
        let Time { stops, held, lost, still, .. } = &mut *t;
        let mut done = std::mem::take(lost);
        let before = stops.len();
        stops.retain(|id, s| {
            now < s.until && casters.iter().any(|p| p.uuid == *id && p.entity_id as u32 == s.entity && p.dimension == s.dimension && p.health > 0.0)
        });
        held.retain(|mob, who| {
            let on = stops.contains_key(who);
            if !on {
                done.push(*mob);
            }
            on
        });
        let mut runs = Vec::new();
        still.retain(|id, (who, way)| {
            let on = stops.contains_key(who);
            if !on {
                runs.push((*id, *way));
            }
            on
        });
        HANGING.store(!still.is_empty(), Ordering::Relaxed);
        (done, runs, stops.len() < before, stops.keys().copied().collect::<Vec<_>>())
    };
    for (id, way) in runs {
        if let Some(e) = host.entity(id) {
            let _ = e.set_velocity(host, way);
        }
    }
    // Now and then too: one who left in stopped time still has it when they come back.
    if ended || now % 40 == 0 {
        for p in casters.iter().filter(|p| !stops.contains(&p.uuid)) {
            if has_tag(host, p.entity_id as u32, HALTS_TAG)
                && let Some(e) = host.entity(p.entity_id as u32)
            {
                let _ = e.remove_tag(host, HALTS_TAG);
            }
        }
    }
    for id in done {
        let_go(host, id);
    }
    for who in stops {
        let Some(p) = casters.iter().find(|p| p.uuid == who) else { continue };
        hang(host, p, now);
        if now % 2 == 0 {
            for id in crate::items::around(host, p, REACH) {
                if TIME.lock().is_ok_and(|t| t.held.contains_key(&id)) {
                    continue;
                }
                let Some(e) = host.entity(id) else { continue };
                let Some(mob) = host.mob(e) else { continue };
                if mob.ai_paused(host) == Some(false) && mob.set_ai_paused(host, true).is_ok() {
                    let _ = e.add_tag(host, HELD_TAG);
                    if let Ok(mut t) = TIME.lock() {
                        t.held.insert(id, who);
                    }
                }
            }
        }
    }
    let held: Vec<u32> = TIME.lock().map(|t| t.held.keys().copied().collect()).unwrap_or_default();
    for id in held {
        match host.entity(id) {
            Some(e) => {
                let _ = e.set_velocity(host, [0.0; 3]);
            }
            None => {
                TIME.lock().ok().and_then(|mut t| t.held.remove(&id));
            }
        }
    }
}

/// A mob joins the level: one still held from a time that is over is let go.
pub fn joined(host: &dyn ServerHost, id: u32) {
    let held = host.entity(id).and_then(|e| e.tags(host)).is_some_and(|t| t.iter().any(|t| t == HELD_TAG));
    if held && let Ok(mut t) = TIME.lock() && !t.held.contains_key(&id) {
        t.lost.push(id);
    }
}

pub fn forget() {
    if let Ok(mut t) = TIME.lock() {
        *t = Time::default();
        HANGING.store(false, Ordering::Relaxed);
    }
    if let Ok(mut g) = GUIDED.lock() {
        g.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn drawn_all_the_way_it_does_eight() {
        assert_eq!((aimed(DRAWN), aimed(FULL), aimed(9999)), (7.0, 8.0, 8.0));
        assert!(aimed(12) > 7.0 && aimed(12) < 8.0);
    }

    #[test]
    fn it_throws_what_it_has() {
        assert_eq!(throws(0, 1), 1);
        assert_eq!(throws(0, 4), 4);
        assert_eq!(throws(6, 4), 2);
        assert_eq!(throws(8, 1), 0);
    }

    fn fly(mut pos: V3, mut way: V3, look: V3, ticks: u32) -> (V3, V3) {
        for _ in 0..ticks {
            way = turned(pos, way, V3::ZERO, look);
            assert!((way.length() - 1.0).abs() < 1e-6);
            pos = pos + way * SPEED;
        }
        (pos, way)
    }

    #[test]
    fn a_knife_goes_where_she_looks() {
        let ahead = v3(0.0, 0.0, 1.0);
        let (pos, way) = fly(v3(0.0, 0.0, 1.0), ahead, ahead, 10);
        assert!(pos.x.abs() < 1e-6 && way.z > 0.999);
        // She looks to the side, and then right behind her.
        for look in [v3(1.0, 0.0, 0.0), v3(0.0, 0.0, -1.0), v3(0.0, 1.0, 0.0)] {
            let (p, w) = fly(pos, way, look, 50);
            let off = (p - look * p.length()).length();
            assert!(off < 1.0, "{look:?}: {off} off her line");
            assert!((w - look).length() < 0.2);
        }
    }

    #[test]
    fn it_turns_no_more_than_so_far_in_a_tick() {
        let way = v3(0.0, 0.0, 1.0);
        let new = turned(v3(0.0, 0.0, 10.0), way, V3::ZERO, v3(0.0, 0.0, -1.0));
        let along = new.x * way.x + new.y * way.y + new.z * way.z;
        assert!(along.acos().to_degrees() < TURN + 0.01);
    }
}
