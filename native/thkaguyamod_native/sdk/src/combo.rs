//! The Mochi Hammer's two-hit combo: its first hit on a mob leaves it no invulnerability, so a
//! second hammer hit lands while the mob is still in the air from the first's knockback. A
//! second hit on a mob back on the ground, or a third, is held off as vanilla's invulnerability
//! would (10 ticks from the first hit).
//!
//! The damage hook sees the level alone: the hammer's item key is taken at registration, and
//! whether each mob it hit is in the air is read each server tick.

use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{LazyLock, Mutex};

use mod_api::{ItemKey, ItemStack, Registrar, ServerHost};

pub const HAMMER: &str = "thkaguyamod:mochi_hammer";
/// Vanilla's window after a hit in which another is ignored, in ticks.
const IFRAMES: u64 = 10;

static KEY: Mutex<Option<ItemKey>> = Mutex::new(None);
static TICK: AtomicU64 = AtomicU64::new(0);

#[derive(Clone, Copy, Debug, PartialEq)]
struct Combo {
    /// The tick of the first hit.
    at: u64,
    /// Whether the mob was off the ground at the last tick.
    airborne: bool,
    /// The second hit has landed.
    done: bool,
}

static COMBOS: LazyLock<Mutex<HashMap<i32, Combo>>> = LazyLock::new(Default::default);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hit {
    /// A fresh hit: it starts a combo and leaves no invulnerability.
    First,
    /// The combo's second hit, in the air: it lands, with vanilla's invulnerability after it.
    Second,
    /// Within the first hit's invulnerability and not a combo's second: held off.
    Held,
}

pub fn register(r: &mut dyn Registrar) {
    if let Ok(mut k) = KEY.lock() {
        *k = Some(r.item_key(HAMMER));
    }
}

pub fn is_hammer(stack: Option<&ItemStack>) -> bool {
    stack.is_some_and(|s| KEY.lock().is_ok_and(|k| *k == Some(s.item())))
}

/// Once a tick: whether each mob in a combo is in the air; combos past their window are dropped.
pub fn server_tick(host: &mut dyn ServerHost) {
    let now = TICK.fetch_add(1, Ordering::Relaxed) + 1;
    let Ok(mut combos) = COMBOS.lock() else { return };
    combos.retain(|_, c| now.saturating_sub(c.at) < IFRAMES);
    for (id, c) in combos.iter_mut() {
        let on_ground = u32::try_from(*id).ok().and_then(|id| host.entity(id)).and_then(|e| e.on_ground(host));
        c.airborne = on_ground == Some(false);
    }
}

fn decide(prev: Option<Combo>, now: u64) -> Hit {
    match prev {
        Some(c) if now.saturating_sub(c.at) < IFRAMES => {
            if !c.done && c.airborne {
                Hit::Second
            } else {
                Hit::Held
            }
        }
        _ => Hit::First,
    }
}

/// A hammer hit on `victim`: what it is, with the combo noted.
pub fn hit(victim: i32) -> Hit {
    let now = TICK.load(Ordering::Relaxed);
    let Ok(mut combos) = COMBOS.lock() else { return Hit::First };
    let hit = decide(combos.get(&victim).copied(), now);
    match hit {
        Hit::First => {
            combos.insert(victim, Combo { at: now, airborne: false, done: false });
        }
        Hit::Second => {
            if let Some(c) = combos.get_mut(&victim) {
                c.done = true;
            }
        }
        Hit::Held => {}
    }
    hit
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn two_hits_in_the_air_then_held_off() {
        assert_eq!(decide(None, 100), Hit::First);
        let first = Combo { at: 100, airborne: false, done: false };
        assert_eq!(decide(Some(first), 102), Hit::Held, "still on the ground");
        let up = Combo { airborne: true, ..first };
        assert_eq!(decide(Some(up), 103), Hit::Second);
        assert_eq!(decide(Some(Combo { done: true, ..up }), 105), Hit::Held, "no third hit");
        assert_eq!(decide(Some(up), 110), Hit::First, "past the window: a fresh hit");
    }
}
