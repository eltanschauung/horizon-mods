//! Meiling's body (Lunatic tags her, and gives her fists their weight):
//! - With her heart awake and both hands empty, each punch she lands is followed by one with the
//!   other hand, as hard as the first was, and she digs left and right, twice as fast.
//! - Her stomp (Lunatic's Magic page asks for it with [`STOMP_TAG`]): a wave runs out along the
//!   ground from her feet, hurts each monster it passes once, less the farther it has come, and
//!   throws it up and back. Cast in the air, she comes down first.

use std::collections::{HashMap, HashSet};
use std::sync::{LazyLock, Mutex};

use mod_api::{AttributeModifier, AttributeOperation, EquipmentSlot, Hand, LivingIncomingDamageEvent, ModifierLifetime, ParticleKey, ParticleOptions, ServerHost, Text};

use crate::items::sound;
use crate::sdk::{Caster, SpellHost};
use crate::seiga::{has_tag, hunger, spell_boost};
use crate::vec::{V3, v3};

pub const STOMP_TAG: &str = "thkaguyamod.meiling_stomp";
const MEILING_TAG: &str = "gensokyo_flight.perk.meiling";
const AWAKE_TAG: &str = "gensokyo_flight.heart_awake";

/// The left hand comes this many ticks after the right, if what it hit is still this near.
const AFTER: u64 = 4;
const ARM: f64 = 5.0;
/// The player's own game reads this too, and swings both hands by it.
const DIG_ID: &str = "thkaguyamod:left_and_right";

const RECHARGE: u64 = 10 * 20;
/// A food point.
const HUNGER: i32 = 8;
const REACH: f64 = 8.0;
/// Blocks the wave runs in a tick.
const RUNS: f64 = 1.0;
const HARM: (f32, f32) = (10.0, 5.0);
/// How far above or below her feet it still catches.
const HIGH: f64 = 2.5;
/// Falling longer than this, the stomp is off.
const FALLS: u64 = 5 * 20;

struct Left {
    who: u32,
    at: u32,
    due: u64,
    harm: f32,
}

struct Wave {
    who: u32,
    dimension: String,
    middle: V3,
    run: f64,
    boost: f32,
    hit: HashSet<u32>,
}

#[derive(Default)]
struct State {
    now: u64,
    /// Those whose left hand follows.
    both: HashSet<u32>,
    /// Those who have [`DIG_ID`].
    digs: HashSet<u32>,
    left: Vec<Left>,
    /// Whose left hand is landing now: it calls for no other.
    landing: Option<u32>,
    ready: HashMap<u128, u64>,
    /// On her way down to stomp, and since when.
    down: HashMap<u128, u64>,
    waves: Vec<Wave>,
}

static STATE: LazyLock<Mutex<State>> = LazyLock::new(Default::default);
static PUFF: LazyLock<Mutex<Option<ParticleKey>>> = LazyLock::new(Default::default);

pub fn register(r: &mut dyn mod_api::Registrar) {
    if let Ok(mut p) = PUFF.lock() {
        *p = Some(r.particle_key("minecraft:cloud"));
    }
}

/// A hit is about to land: a punch of hers calls the other hand.
pub fn punched(event: &mut LivingIncomingDamageEvent<'_>) {
    let who = event.source.causing as u32;
    if event.source.damage_type != "minecraft:player_attack" || event.source.direct != event.source.causing || event.weapon.is_some() {
        return;
    }
    let Ok(mut s) = STATE.lock() else { return };
    if s.landing == Some(who) || !s.both.contains(&who) || s.left.len() >= 64 {
        return;
    }
    let (due, harm) = (s.now + AFTER, event.container.original());
    s.left.push(Left { who, at: event.entity as u32, due, harm });
    // Else the second would be let through no sooner than half a second on.
    event.container.set_post_attack_invulnerability_ticks(0);
}

/// What the wave does `run` blocks out.
pub fn harm(run: f64) -> f32 {
    let t = (run / REACH).clamp(0.0, 1.0) as f32;
    HARM.0 + (HARM.1 - HARM.0) * t
}

/// Whether the wave, from `from` to `to` blocks out this tick, passes what stands `off` from its middle.
fn passes(off: V3, from: f64, to: f64) -> bool {
    let far = off.x.hypot(off.z);
    far >= from && far < to && off.y.abs() <= HIGH
}

fn left_hands(host: &mut dyn ServerHost, now: u64) {
    let due: Vec<Left> = {
        let Ok(mut s) = STATE.lock() else { return };
        let (due, keep) = s.left.drain(..).partition(|l| l.due <= now);
        s.left = keep;
        due
    };
    for l in due {
        let (Some(her), Some(it)) = (host.entity(l.who), host.entity(l.at)) else { continue };
        let still = STATE.lock().is_ok_and(|s| s.both.contains(&l.who));
        let (Some(a), Some(b)) = (her.position(host), it.position(host)) else { continue };
        if !still || (V3::from_array(a) - V3::from_array(b)).length() > ARM {
            continue;
        }
        if let Some(living) = host.living(her) {
            let _ = living.swing(host, Hand::Off, true);
        }
        if let Ok(mut s) = STATE.lock() {
            s.landing = Some(l.who);
        }
        let _ = it.hurt(host, "minecraft:player_attack", l.harm, Some(her), Some(her));
        if let Ok(mut s) = STATE.lock() {
            s.landing = None;
        }
    }
}

fn stomp(host: &mut dyn ServerHost, p: &Caster) {
    let me = p.entity_id as u32;
    let boost = spell_boost(host, me);
    if let Ok(mut s) = STATE.lock() {
        let middle = V3::from_array(p.position);
        s.waves.push(Wave { who: me, dimension: p.dimension.clone(), middle, run: 0.0, boost, hit: HashSet::new() });
    }
    sound(host, p, "minecraft:item.mace.smash_ground_heavy", 0.8);
}

fn cast(host: &mut dyn ServerHost, p: &Caster, now: u64) {
    let left = STATE.lock().ok().and_then(|s| s.ready.get(&p.uuid).filter(|r| !p.rested && now < **r).map(|r| r - now));
    if let Some(left) = left {
        host.action_bar(p.uuid, Text::literal(format!("Recharging: {}s", left.div_ceil(20))));
        return;
    }
    if p.game_mode != 1 {
        hunger(host, p, HUNGER);
    }
    if let Ok(mut s) = STATE.lock() {
        s.ready.retain(|_, r| now < *r);
        s.ready.insert(p.uuid, now + RECHARGE);
        s.down.insert(p.uuid, now);
    }
}

fn run(host: &mut dyn ServerHost) {
    let waves = STATE.lock().map(|mut s| std::mem::take(&mut s.waves)).unwrap_or_default();
    let puff = PUFF.lock().ok().and_then(|p| *p);
    for mut w in waves {
        let (from, to) = (w.run, w.run + RUNS);
        for (id, kind, b) in crate::bodies(host, &w.dimension) {
            let feet = v3((b[0][0] + b[1][0]) / 2.0, b[0][1], (b[0][2] + b[1][2]) / 2.0);
            let off = feet - w.middle;
            if id == w.who || crate::own_pet(host, id, &kind, w.who) || kind.starts_with("alice_dolls:") || !passes(off, from, to) || !w.hit.insert(id) {
                continue;
            }
            let _ = host.hurt_in(&w.dimension, id, harm(from) * w.boost, "minecraft:mob_attack", Some(w.who));
            let far = off.x.hypot(off.z).max(0.1);
            host.push_mob(&w.dimension, id, [off.x / far * 0.6, 0.55, off.z / far * 0.6]);
        }
        if let (Some(level), Some(key)) = (host.level(&w.dimension), puff) {
            let n = (8.0 + to * 4.0) as i32;
            for i in 0..n {
                let a = f64::from(i) / f64::from(n) * std::f64::consts::TAU;
                let at = [w.middle.x + a.cos() * to, w.middle.y + 0.15, w.middle.z + a.sin() * to];
                level.send_particles(host, &ParticleOptions::simple(key), None, at, [0.1, 0.05, 0.1], 0.02, 1);
            }
        }
        w.run = to;
        if w.run < REACH
            && let Ok(mut s) = STATE.lock()
        {
            s.waves.push(w);
        }
    }
}

/// Both hands dig twice as fast as one.
fn dig(host: &mut dyn ServerHost) {
    let changed: Vec<(u32, bool)> = {
        let Ok(mut s) = STATE.lock() else { return };
        let changed = s.both.symmetric_difference(&s.digs).map(|id| (*id, s.both.contains(id))).collect();
        s.digs = s.both.clone();
        changed
    };
    for (id, on) in changed {
        let Some(l) = host.entity(id).and_then(|e| host.living(e)) else { continue };
        let Some(key) = mod_api::Identifier::parse_namespaced(DIG_ID) else { return };
        if on {
            let m = AttributeModifier::new(key, 1.0, AttributeOperation::AddMultipliedTotal);
            let _ = l.replace_attribute_modifier(host, "minecraft:block_break_speed", m, ModifierLifetime::Transient);
        } else {
            let _ = l.remove_attribute_modifier(host, "minecraft:block_break_speed", &key);
        }
    }
}

/// Each server tick.
pub fn tick(host: &mut dyn ServerHost) {
    let now = {
        let Ok(mut s) = STATE.lock() else { return };
        s.now += 1;
        s.both.clear();
        s.now
    };
    for p in host.casters() {
        let me = p.entity_id as u32;
        if has_tag(host, me, STOMP_TAG) {
            if let Some(e) = host.entity(me) {
                let _ = e.remove_tag(host, STOMP_TAG);
            }
            cast(host, &p, now);
        }
        if has_tag(host, me, MEILING_TAG)
            && has_tag(host, me, AWAKE_TAG)
            && let Some(l) = host.entity(me).and_then(|e| host.living(e))
            && [EquipmentSlot::MainHand, EquipmentSlot::OffHand].into_iter().all(|s| l.equipment(host, s).is_none_or(|s| s.count() == 0))
            && let Ok(mut s) = STATE.lock()
        {
            s.both.insert(me);
        }
        let falling = STATE.lock().ok().and_then(|s| s.down.get(&p.uuid).copied());
        let Some(since) = falling else { continue };
        let Some(e) = host.entity(me) else { continue };
        let landed = e.on_ground(host) == Some(true);
        if landed || now > since + FALLS || p.health <= 0.0 {
            if let Ok(mut s) = STATE.lock() {
                s.down.remove(&p.uuid);
            }
            if landed && p.health > 0.0 {
                stomp(host, &p);
            }
        }
    }
    dig(host);
    left_hands(host, now);
    run(host);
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
    fn the_wave_weakens_as_it_runs() {
        assert_eq!(harm(0.0), 10.0);
        assert_eq!(harm(REACH), 5.0);
        assert!(harm(3.0) > harm(4.0));
    }

    #[test]
    fn it_passes_everything_within_reach_once() {
        for d in [0.0, 0.5, 1.0, 4.2, 7.99] {
            let n = (0..8).filter(|i| passes(v3(d, 1.0, 0.0), f64::from(*i), f64::from(*i) + RUNS)).count();
            assert_eq!(n, 1, "{d}");
        }
        assert!(!passes(v3(0.5, 4.0, 0.0), 0.0, 1.0), "well above it");
    }
}
