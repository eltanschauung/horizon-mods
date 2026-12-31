//! The danmaku weapons that charge: held, the use key only charges them (Gensokyo Flight counts,
//! shows how far and makes what is fired stronger), and they fire as it is let go. A tap fires as
//! ever. Without Flight they fire on the click.

use std::collections::HashMap;
use std::sync::{LazyLock, Mutex};

use mod_api::{Hand, ItemPlace, ServerHost};

use crate::sdk::{Caster, SpellHost};
use crate::seiga::has_tag;

/// Flight's: the weapon in her hands charges; her use key is down; how far it was charged as it was
/// let go, in hundredths.
const CHARGES_TAG: &str = "gensokyo_flight.charges";
const HOLDING_TAG: &str = "gensokyo_flight.charge_held";
const CHARGED_TAG: &str = "gensokyo_flight.charge_pct.";
/// Flight hears of the key a tick or so after the click.
const HEARS: u32 = 2;

const WEAPONS: [&str; 7] = ["lunatic:third_eye", crate::nue::TRIDENT, crate::suwako::RING, crate::iku::RIBBON, crate::gun::GUN, crate::ran::CARD, crate::yuyuko::FAN];

struct Wait {
    hand: Hand,
    item: String,
    age: u32,
}

static WAITS: LazyLock<Mutex<HashMap<u128, Wait>>> = LazyLock::new(Default::default);

/// Whether the click with `item` waits for the key to be let go.
pub fn waits(host: &dyn ServerHost, p: &Caster, hand: Hand, item: &str) -> bool {
    // Sneaking, the fan gathers petals.
    if !WEAPONS.contains(&item) || (item == crate::yuyuko::FAN && p.sneaking) || !has_tag(host, p.entity_id as u32, CHARGES_TAG) {
        return false;
    }
    let Ok(mut w) = WAITS.lock() else { return false };
    w.entry(p.uuid).or_insert_with(|| Wait { hand, item: item.to_owned(), age: 0 });
    true
}

/// Those asked for with tags (the Grimoires, the wrench), by player and which: for how many ticks.
static ASKS: LazyLock<Mutex<HashMap<(u128, &'static str), u32>>> = LazyLock::new(Default::default);

/// Whether what `asked` for `what` fires this tick: as the key is let go, where it charges.
pub fn lets_go(host: &dyn ServerHost, p: &Caster, what: &'static str, asked: bool) -> bool {
    let me = p.entity_id as u32;
    let Ok(mut a) = ASKS.lock() else { return asked };
    if !has_tag(host, me, CHARGES_TAG) {
        a.remove(&(p.uuid, what));
        return asked;
    }
    step(&mut a, (p.uuid, what), asked, has_tag(host, me, HOLDING_TAG))
}

fn step(asks: &mut HashMap<(u128, &'static str), u32>, key: (u128, &'static str), asked: bool, held: bool) -> bool {
    if asked {
        asks.entry(key).or_insert(0);
    }
    let Some(age) = asks.get_mut(&key) else { return false };
    *age += 1;
    let fires = *age > HEARS && !held;
    if fires {
        asks.remove(&key);
    }
    fires
}

/// `what` is no longer in her hand: it fires no more.
pub fn drop_ask(player: u128, what: &'static str) {
    if let Ok(mut a) = ASKS.lock() {
        a.remove(&(player, what));
    }
}

/// Whether the key that charges is down.
pub fn holding(host: &dyn ServerHost, me: u32) -> bool {
    has_tag(host, me, CHARGES_TAG) && has_tag(host, me, HOLDING_TAG)
}

fn share(tag: &str) -> Option<f32> {
    tag.strip_prefix(CHARGED_TAG)?.parse::<u8>().ok().map(|n| f32::from(n.min(100)) / 100.0)
}

/// How far what `me` now fires was charged, 0 to 1.
pub fn charged(host: &dyn ServerHost, me: u32) -> f32 {
    host.entity(me).and_then(|e| e.tags(host)).and_then(|t| t.iter().find_map(|t| share(t))).unwrap_or(0.0)
}

/// Each server tick: those let go fire.
pub fn tick(host: &mut dyn ServerHost) {
    let Ok(mut waits) = WAITS.lock().map(|mut w| std::mem::take(&mut *w)) else { return };
    if waits.is_empty() {
        return;
    }
    let mut kept = HashMap::new();
    for p in host.casters() {
        let Some(mut w) = waits.remove(&p.uuid) else { continue };
        let there = (ItemPlace::PlayerHand { player: p.uuid, hand: w.hand })
            .stack(host)
            .is_some_and(|s| crate::moved::id(host, &s) == w.item && !crate::endure::spent(host, &s));
        if !there || p.health <= 0.0 {
            continue;
        }
        w.age += 1;
        if w.age <= HEARS || has_tag(host, p.entity_id as u32, HOLDING_TAG) {
            kept.insert(p.uuid, w);
            continue;
        }
        let paid = crate::gun::paid();
        let _ = crate::items::use_as(host, &w.item, &p);
        if crate::gun::paid() != paid {
            crate::endure::wear(host, &p, w.hand);
        }
    }
    if let Ok(mut w) = WAITS.lock() {
        w.extend(kept);
    }
}

pub fn forget() {
    if let Ok(mut w) = WAITS.lock() {
        w.clear();
    }
    if let Ok(mut a) = ASKS.lock() {
        a.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_was_asked_fires_once_as_the_key_is_let_go() {
        let mut a = HashMap::new();
        let mut tick = |asked, held| step(&mut a, (1, "book"), asked, held);
        assert!(!tick(true, false) && !tick(false, true) && !tick(true, true) && !tick(true, true));
        assert!(tick(false, false) && !tick(false, false));
        // A tap.
        assert!(!tick(true, false) && !tick(false, false) && tick(false, false) && !tick(false, false));
    }

    #[test]
    fn it_reads_how_far_flight_says() {
        assert_eq!((share("gensokyo_flight.charge_pct.50"), share("gensokyo_flight.charge_pct.200"), share("other")), (Some(0.5), Some(1.0), None));
    }
}
