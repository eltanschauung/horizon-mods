//! Jo'on's Golden Tornado, readied and then charged for as long as she sneaks, as Iku's lightning
//! is: gold that whirls away where she looks. The first quarter of its charge is hers; each one
//! after it takes a level of the wealth she has bought (Lunatic says how many she has, and takes
//! them once it is fired).

use std::collections::HashMap;
use std::sync::{LazyLock, Mutex};

use mod_api::{ServerHost, Text};

use crate::items::{color, sound};
use crate::pattern::Fire;
use crate::props::puff;
use crate::sdk::{Caster, SpellHost};
use crate::seiga::{has_tag, hunger, pay_levels, spell_boost};
use crate::shot::{form, shot_full};
use crate::vec::{V3, angle, rotate, v3};

pub const TORNADO_TAG: &str = "thkaguyamod.joon_tornado";
/// Lunatic's: her wealth level while it is readied, and how many levels to take.
const WEALTH_TAG: &str = "lunatic.wealth.";
const TAKE_TAG: &str = "lunatic.wealth_take.";

const STEP_TICKS: u32 = 20;
pub const STEPS: u32 = 4;
/// As the other danmaku spells: two fifths of a level (VEXP first, at double), and a food point.
const TENTHS: u32 = 8;
const LEVELS: f32 = 0.4;
const HUNGER: i32 = 8;
const RECHARGE: u64 = 15 * 20;

const ROWS: i32 = 6;
/// How far each turns about the tornado's middle in a tick, in degrees, and how fast it goes on.
const TURN: f32 = 14.0;
const SPEED: f64 = 1.0;
const TICKS: i32 = 45;

#[derive(Default)]
struct State {
    now: u64,
    /// Ticks each has charged.
    charge: HashMap<u128, u32>,
    ready: HashMap<u128, u64>,
}

static STATE: LazyLock<Mutex<State>> = LazyLock::new(Default::default);

/// How far `wealth` levels let it be charged.
fn most(wealth: u8) -> u32 {
    (1 + u32::from(wealth)).min(STEPS)
}

/// The levels of wealth `steps` of charge take.
fn takes(steps: u32) -> u32 {
    steps.clamp(1, STEPS) - 1
}

/// What `steps` of charge make of it: its arms, each shot's damage, and how wide it is.
fn gold(steps: u32) -> (u32, f32, f64) {
    let more = takes(steps);
    (3 + more, 3.0 + more as f32, 0.7 + 0.15 * f64::from(more))
}

/// Arms of gold that turn about where she looks, row after row, no wider at the end than at first.
fn tornado(f: &mut Fire<'_>, from: V3, yaw: f32, pitch: f32, steps: u32, boost: f32) {
    let (arms, damage, wide) = gold(steps);
    let (look, up, side) = (angle(yaw, pitch), angle(yaw, pitch - 90.0), angle(yaw + 90.0, 0.0));
    let around = wide * f64::from(TURN).to_radians();
    for row in 0..ROWS {
        for arm in 0..arms {
            let at = (360.0 / f64::from(arms) * f64::from(arm) + 25.0 * f64::from(row)).to_radians();
            let out = side * at.cos() + up * at.sin();
            let way = look * SPEED + rotate(look, out, 90.0) * around;
            let delay = 2 * row;
            let d = shot_full(form::PEARL, color::YELLOW, 0.3 + 0.05 * takes(steps) as f32, damage * boost, delay, delay + TICKS, 0);
            let speed = way.length();
            f.shot_turning(from + out * wide, way.normalize(), 0.0, look, TURN, 9999, speed, speed, 0.0, V3::ZERO, d);
        }
    }
}

fn wealth(host: &dyn ServerHost, me: u32) -> u8 {
    host.entity(me).and_then(|e| e.tags(host)).and_then(|t| t.iter().find_map(|t| t.strip_prefix(WEALTH_TAG)?.parse().ok())).unwrap_or(0)
}

fn fire(host: &mut dyn ServerHost, p: &Caster, steps: u32, free: bool, now: u64) {
    if !pay_levels(host, p, TENTHS, LEVELS) {
        host.action_bar(p.uuid, Text::literal("Needs experience or VEXP"));
        return;
    }
    let me = p.entity_id as u32;
    if p.game_mode != 1 {
        hunger(host, p, HUNGER);
    }
    if let Ok(mut s) = STATE.lock() {
        s.ready.retain(|_, t| now < *t);
        s.ready.insert(p.uuid, now + RECHARGE);
    }
    let took = if free { 0 } else { takes(steps) };
    if took > 0 && let Some(e) = host.entity(me) {
        let _ = e.add_tag(host, &format!("{TAKE_TAG}{took}"));
        host.action_bar(p.uuid, Text::literal(format!("Spent {took} wealth level{}", if took == 1 { "" } else { "s" })));
    }
    let boost = spell_boost(host, me);
    let from = V3::from_array(p.position) + v3(0.0, f64::from(p.eye_height), 0.0) + angle(p.yaw, p.pitch);
    crate::fire_now(&p.dimension, me, |f| tornado(f, from, p.yaw, p.pitch, steps, boost));
    sound(host, p, "minecraft:block.amethyst_block.chime", 0.6);
    sound(host, p, "minecraft:entity.breeze.shoot", 1.3 - 0.1 * steps as f32);
}

/// A tick of it readied, with `ticks` charged: how many now, or none once it is fired.
fn charging(host: &mut dyn ServerHost, p: &Caster, ticks: u32, now: u64) -> Option<u32> {
    let me = p.entity_id as u32;
    let free = p.free || p.game_mode == 1;
    let most = if free { STEPS } else { most(wealth(host, me)) };
    if !p.sneaking {
        if ticks == 0 {
            return Some(0);
        }
        // Wealth may have worn off since; let go early, it is as one quarter.
        fire(host, p, (ticks / STEP_TICKS).clamp(1, most), free, now);
        return None;
    }
    if ticks >= STEP_TICKS * STEPS {
        return Some(ticks);
    }
    let next = ticks + 1;
    let step = next / STEP_TICKS;
    if next % STEP_TICKS == 0 {
        if step > most {
            host.action_bar(p.uuid, Text::literal(format!("Golden Tornado: {most} of {STEPS}. More takes another wealth level (Spend Wealth)")));
            return Some(ticks - (STEP_TICKS - 1));
        }
        host.action_bar(p.uuid, Text::literal(format!("Golden Tornado: {step} of {STEPS}")));
        sound(host, p, "minecraft:block.respawn_anchor.charge", 1.2 + 0.2 * step as f32);
    }
    if next % 4 == 0 {
        puff(host, &p.dimension, "minecraft:wax_on", V3::from_array(p.position) + v3(0.0, 1.0, 0.0), 0.4, 0.3, 2 + step as i32);
    }
    Some(next)
}

/// Each server tick.
pub fn tick(host: &mut dyn ServerHost) {
    let Ok((now, mut charge)) = STATE.lock().map(|mut s| {
        s.now += 1;
        (s.now, std::mem::take(&mut s.charge))
    }) else {
        return;
    };
    let mut kept = HashMap::new();
    for p in host.casters() {
        let me = p.entity_id as u32;
        if !has_tag(host, me, TORNADO_TAG) {
            continue;
        }
        let had = charge.remove(&p.uuid);
        let rest = STATE.lock().ok().and_then(|s| s.ready.get(&p.uuid).copied()).filter(|r| !p.rested && now < *r);
        let left = if p.health <= 0.0 {
            None
        } else if let Some(ready) = rest {
            host.action_bar(p.uuid, Text::literal(format!("Recharging: {}s", (ready - now).div_ceil(20))));
            None
        } else {
            if had.is_none() {
                host.action_bar(p.uuid, Text::literal("Hold sneak to charge the gold; let go to send it"));
            }
            charging(host, &p, had.unwrap_or(0), now)
        };
        match left {
            Some(t) => {
                kept.insert(p.uuid, t);
            }
            None => {
                if let Some(e) = host.entity(me) {
                    let _ = e.remove_tag(host, TORNADO_TAG);
                }
            }
        }
    }
    if let Ok(mut s) = STATE.lock() {
        s.charge = kept;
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
    use crate::shot::Shot;
    use crate::vec::Rng;

    fn shots(steps: u32) -> Vec<Shot> {
        let (mut out, mut rng) = (Vec::new(), Rng::new(7));
        tornado(&mut Fire { out: &mut out, rng: &mut rng }, V3::ZERO, 0.0, 0.0, steps, 1.0);
        out
    }

    #[test]
    fn a_quarter_takes_no_wealth_and_the_rest_a_level_each() {
        assert_eq!([0, 1, 2, 3, 4].map(takes), [0, 0, 1, 2, 3]);
        assert_eq!([0, 1, 2, 3, 10].map(most), [1, 2, 3, 4, 4]);
        // She is never let past what she can pay.
        assert!((0..=10).all(|w| takes(most(w)) <= u32::from(w)));
    }

    #[test]
    fn wealth_makes_more_of_it() {
        assert_eq!([1, 2, 3, 4].map(|s| shots(s).len()), [18, 24, 30, 36]);
        assert_eq!([gold(1).1, gold(4).1], [3.0, 6.0]);
    }

    #[test]
    fn it_whirls_straight_ahead() {
        let ahead = angle(0.0, 0.0);
        for steps in 1..=STEPS {
            let wide = gold(steps).2;
            let mut all = shots(steps);
            for s in &mut all {
                let start = s.pos;
                while s.step() {
                    let on = s.pos.x * ahead.x + s.pos.z * ahead.z;
                    let off = (s.pos - ahead * on).length();
                    assert!((off - wide).abs() < 0.3, "{off} of {wide}");
                }
                assert!((s.pos - start).length() > 30.0);
            }
        }
    }
}
