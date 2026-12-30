//! Spells paid from the heart. Once a heart is awake (it has been full once and fills by itself),
//! the Magic page's spells cost PE and saturation instead of levels or hunger, a fifth less, and
//! the spells that run a while run a quarter longer. The engine's magic calls in here from
//! `src/mixins/spell-*.rs`; it runs for the local player (singleplayer, or the host).

use std::collections::{HashMap, HashSet};
use std::sync::{LazyLock, Mutex};
use std::time::{Duration, Instant};

use crate::{SERVER, characters, roster};

/// PE a point of a spell's cost (a level or a hunger point) is worth: small enough that the
/// dearest spell fits the smallest heart (12 PE).
pub const PE_PER_POINT: f32 = 2.5;
/// What an awake heart pays of a spell's cost.
pub const SAVING: f32 = 0.8;
/// How much longer an awake heart's spells run.
pub const LONGER: f32 = 1.25;
/// Spells that run no longer: their time is their shape, or Lunatic strengthens them itself.
const NOT_LONGER: [&str; 4] = ["lunatic:sunflower_uprising", "lunatic:group_heal", "lunatic:fujiyama_volcano", "lunatic:lucky_rush"];
/// How long the heart shows after a spell paid PE, outside Gensokyo too.
const FLASH: Duration = Duration::from_secs(3);

static CASTER: Mutex<Option<u128>> = Mutex::new(None);
static FLASHED: LazyLock<Mutex<HashMap<u128, Instant>>> = LazyLock::new(Default::default);
/// Per player: saturation (then food) spells have cost, for the server tick to take.
static OWED_FOOD: LazyLock<Mutex<HashMap<u128, f32>>> = LazyLock::new(Default::default);

/// Food level and saturation after `take` is paid: saturation first, then whole food points.
pub fn after_meal(level: i32, saturation: f32, take: f32) -> (i32, f32) {
    let from_saturation = take.min(saturation.max(0.0));
    let saturation = saturation - from_saturation;
    let rest = take - from_saturation;
    if rest <= 1e-4 {
        return (level, saturation);
    }
    let level = (level - rest.ceil() as i32).max(0);
    (level, saturation.min(level as f32))
}

/// The saturation `player`'s spells still owe, taken from the queue.
pub fn take_owed_food(player: u128) -> f32 {
    OWED_FOOD.lock().ok().and_then(|mut o| o.remove(&player)).unwrap_or(0.0)
}
/// Players whose current cast has been looked at, and the effect spells already lengthened.
static CAST_SEEN: LazyLock<Mutex<HashSet<u128>>> = LazyLock::new(Default::default);
static EFFECTS_SEEN: LazyLock<Mutex<HashMap<u128, HashSet<String>>>> = LazyLock::new(Default::default);

/// Suika's giant also takes a whole level, or two of VEXP first: those who just became one and owe
/// it, and those who couldn't pay.
const GIANT: &str = "lunatic:gigantification";
pub const GIANT_STEPS: u32 = 20;
static OWES_LEVEL: LazyLock<Mutex<HashSet<u128>>> = LazyLock::new(Default::default);
static NO_LEVEL: LazyLock<Mutex<HashSet<u128>>> = LazyLock::new(Default::default);

/// Whether `player` just became a giant and hasn't paid the level for it.
pub fn take_owed_level(player: u128) -> bool {
    OWES_LEVEL.lock().is_ok_and(|mut o| o.remove(&player))
}

/// Whether `player` has a level, or the VEXP for one.
pub fn set_level(player: u128, has: bool) {
    if let Ok(mut n) = NO_LEVEL.lock() {
        if has { n.remove(&player) } else { n.insert(player) };
    }
}

/// Whether the caster can't pay a giant's level.
pub fn caster_lacks_level() -> bool {
    CASTER.lock().ok().and_then(|c| *c).is_some_and(|p| !is_free(p) && NO_LEVEL.lock().is_ok_and(|n| n.contains(&p)))
}

/// Whether the caster is flying now: a giant can't be made in the air.
pub fn caster_flying() -> bool {
    CASTER.lock().ok().and_then(|c| *c).is_some_and(crate::flying_now)
}

/// PE and saturation a spell of `points` costs an awake heart.
pub fn price(points: i32) -> (f32, f32) {
    let p = points.max(0) as f32 * SAVING;
    (p * PE_PER_POINT, p)
}

fn awake(player: u128) -> bool {
    SERVER.lock().ok().and_then(|s| s.fliers.get(&player).map(|f| f.heart.awake)).unwrap_or(false)
}

/// Each tick before the magic: who casts, and whether their heart is awake.
pub fn caster(player: u128) -> bool {
    if let Ok(mut c) = CASTER.lock() {
        *c = Some(player);
    }
    awake(player)
}

/// Who pays nothing for a spell (Lunatic's `/lunatic cost off`, or creative).
static FREE: LazyLock<Mutex<HashSet<u128>>> = LazyLock::new(Default::default);

pub fn set_free(player: u128, free: bool) {
    if let Ok(mut f) = FREE.lock() {
        if free { f.insert(player) } else { f.remove(&player) };
    }
}

fn is_free(player: u128) -> bool {
    FREE.lock().is_ok_and(|f| f.contains(&player))
}

/// Whether the cost of a spell of `points` can be paid. `None`: the heart is asleep and the
/// engine's own price stands; `Some(None)`: it can; `Some(Some(why))`: it cannot.
pub fn check(points: i32, food: i32, saturation: f32) -> Option<Option<String>> {
    let player = (*CASTER.lock().ok()?)?;
    if is_free(player) {
        return Some(None);
    }
    let s = SERVER.lock().ok()?;
    let f = s.fliers.get(&player)?;
    if !f.heart.awake {
        return None;
    }
    let (pe, sat) = price(points);
    if pe <= 0.0 {
        return Some(None);
    }
    if f.heart.locked > 0.0 || f.heart.pe < pe {
        return Some(Some(format!("Needs {pe:.0} PE in your heart")));
    }
    if saturation + food as f32 + 1e-4 < sat {
        return Some(Some(format!("Needs {sat:.1} food or saturation")));
    }
    Some(None)
}

/// Pays a spell of `points` from the heart: the saturation still to take, or `None` to leave the
/// paying to the engine (asleep, or the heart would not pay).
pub fn pay(points: i32) -> Option<f32> {
    let player = (*CASTER.lock().ok()?)?;
    if is_free(player) {
        return Some(0.0);
    }
    let stats = roster::stats(characters::of(player).as_deref());
    let mut s = SERVER.lock().ok()?;
    let f = s.fliers.get_mut(&player)?;
    if !f.heart.awake {
        return None;
    }
    let (pe, sat) = price(points);
    if pe > 0.0 && !f.heart.spend(pe, &stats) {
        return None;
    }
    drop(s);
    if let Ok(mut m) = FLASHED.lock() {
        m.insert(player, Instant::now());
    }
    if sat > 0.0 && let Ok(mut o) = OWED_FOOD.lock() {
        *o.entry(player).or_insert(0.0) += sat;
    }
    Some(sat)
}

/// Whether the heart should show for a moment: a spell just paid PE.
pub fn flashing(player: u128) -> bool {
    FLASHED.lock().ok().and_then(|m| m.get(&player).copied()).is_some_and(|t| t.elapsed() < FLASH)
}

fn lengthened(ticks: u32) -> u32 {
    (ticks as f32 * LONGER).round() as u32
}

/// A cast running (giant, tiny): its new length, once, when the heart is awake as it starts.
pub fn cast_longer(player: u128, id: &str, ticks: u32, awake: bool) -> Option<u32> {
    let first = CAST_SEEN.lock().is_ok_and(|mut s| s.insert(player));
    if first && id == GIANT && !is_free(player) {
        OWES_LEVEL.lock().ok().map(|mut o| o.insert(player));
    }
    (first && awake && !NOT_LONGER.contains(&id)).then(|| lengthened(ticks))
}

/// No cast running.
pub fn cast_over(player: u128) {
    if let Ok(mut s) = CAST_SEEN.lock() {
        s.remove(&player);
    }
}

/// An effect spell running: its new length, once, when the heart is awake.
pub fn effect_longer(player: u128, id: &str, ticks: u32, awake: bool) -> Option<u32> {
    let first = EFFECTS_SEEN.lock().is_ok_and(|mut s| s.entry(player).or_default().insert(id.to_owned()));
    (first && awake && !NOT_LONGER.contains(&id)).then(|| lengthened(ticks))
}

/// The effect spells still running: the others may be lengthened again when next cast.
pub fn effects_now(player: u128, running: &[String]) {
    if let Ok(mut s) = EFFECTS_SEEN.lock()
        && let Some(seen) = s.get_mut(&player)
    {
        seen.retain(|id| running.contains(id));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_spell_eats_saturation_before_food() {
        assert_eq!(after_meal(20, 5.0, 2.0), (20, 3.0));
        assert_eq!(after_meal(20, 1.0, 2.5), (18, 0.0));
        assert_eq!(after_meal(1, 0.0, 3.0), (0, 0.0));
    }

    #[test]
    fn a_giant_owes_one_level() {
        cast_longer(8, GIANT, 400, false);
        cast_longer(8, GIANT, 400, false);
        assert!(take_owed_level(8) && !take_owed_level(8));
        cast_over(8);
        cast_longer(8, "lunatic:miniaturization", 600, false);
        assert!(!take_owed_level(8));
        set_free(8, true);
        cast_over(8);
        cast_longer(8, GIANT, 400, false);
        assert!(!take_owed_level(8));
    }

    #[test]
    fn a_fifth_less_and_a_quarter_longer() {
        assert_eq!(price(5), (10.0, 4.0));
        assert_eq!(price(4).0, 8.0);
        assert_eq!(price(0), (0.0, 0.0));
        assert_eq!(cast_longer(7, "lunatic:gigantification", 400, true), Some(500));
        assert_eq!(cast_longer(7, "lunatic:gigantification", 500, true), None);
        cast_over(7);
        assert_eq!(cast_longer(7, "lunatic:gigantification", 400, false), None);
        cast_over(7);
        assert_eq!(cast_longer(7, "lunatic:sunflower_uprising", 20, true), None);
        assert_eq!(effect_longer(7, "lunatic:reveal", 600, true), Some(750));
        assert_eq!(effect_longer(7, "lunatic:reveal", 600, true), None);
        effects_now(7, &[]);
        assert_eq!(effect_longer(7, "lunatic:reveal", 600, true), Some(750));
        assert_eq!(effect_longer(7, "lunatic:group_heal", 20, true), None);
    }
}
