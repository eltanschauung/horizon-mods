//! Virtual Experience (VEXP): the blue levels in a player's heart, made by the VEXP Converter
//! (`converter.rs`) and spent in place of experience by brooms and magic until it runs out.
//!
//! It is kept in tenths of a level, the smallest price there is (a broom's), as an attachment of
//! the player that other mods may read and take from: `kappa_tech:virtual_experience`, a compound
//! with the one int `tenths`. Touhou Items' spell cards and Yukari's gaps do.

use std::collections::HashMap;
use std::sync::{LazyLock, Mutex};

use mod_api::{AttachmentCodec, AttachmentError, AttachmentType, Compound, Holder, ServerHost, Tag};

/// The tenths of a level in one.
pub const LEVEL: u32 = 10;

static TENTHS: AttachmentType<u32> = AttachmentType {
    namespace: "kappa_tech",
    name: "virtual_experience",
    default: || 0,
    codec: Some(AttachmentCodec { encode, decode }),
    copy_on_death: true,
    sync: false,
};

fn encode(tenths: &u32) -> Result<Compound, AttachmentError> {
    Ok([("tenths".into(), Tag::Int(i32::try_from(*tenths).unwrap_or(i32::MAX)))].into())
}

fn decode(data: &Compound) -> Result<u32, AttachmentError> {
    match data.get(&"tenths".into()) {
        Some(Tag::Int(n)) if *n >= 0 => Ok(*n as u32),
        _ => Err(AttachmentError::Decode),
    }
}

/// What each player had when last looked at, for where the game can only look (`mixins/magic_cost.rs`).
static KNOWN: LazyLock<Mutex<HashMap<u128, u32>>> = LazyLock::new(Default::default);

fn note(player: u128, tenths: u32) {
    if let Ok(mut k) = KNOWN.lock() {
        k.insert(player, tenths);
    }
}

/// The tenths `player` had at most a second ago.
pub fn known(player: u128) -> u32 {
    KNOWN.lock().ok().and_then(|k| k.get(&player).copied()).unwrap_or(0)
}

/// The tenths `player` has: none when they are not here.
pub fn of(host: &mut dyn ServerHost, player: u128) -> u32 {
    let tenths = TENTHS.get_existing(host, Holder::Player(player)).ok().flatten().unwrap_or(0);
    note(player, tenths);
    tenths
}

/// Gives `player` `levels`: whether they got them (not when they are not here). What a creative
/// player is given waits for them to leave creative, as what they had does.
pub fn give(host: &mut dyn ServerHost, player: u128, levels: u32) -> bool {
    if host.player(player).is_none() {
        return false;
    }
    if let Some(kept) = kept(host, player) {
        let kept = kept.saturating_add(levels.saturating_mul(LEVEL)).min(CREATIVE_TENTHS / 2 - 1);
        return SAVED.set(host, Holder::Player(player), kept as i32).is_ok();
    }
    let now = of(host, player).saturating_add(levels.saturating_mul(LEVEL)).min(i32::MAX as u32);
    let given = TENTHS.set(host, Holder::Player(player), now).is_ok();
    if given {
        note(player, now);
    }
    given
}

/// Gensokyo Flight's tags: a VEXP heart, and flying under the heart now.
const VEXP_SPECIAL_TAG: &str = "gensokyo_flight.special.vexp";
const HEART_ON_TAG: &str = "gensokyo_flight.heart_on";
/// What a VEXP heart in heart flight saves on everything paid in VEXP.
pub const FLYING_SAVING: f32 = 0.25;
/// Each such player's saved fraction of a tenth, carried to the next spend.
static SAVED_CARRY: std::sync::LazyLock<std::sync::Mutex<std::collections::HashMap<u128, f32>>> =
    std::sync::LazyLock::new(Default::default);

fn saving(host: &dyn ServerHost, player: u128) -> f32 {
    let tags = host.player(player).and_then(|p| p.entity().tags(host)).unwrap_or_default();
    let vexp = tags.iter().any(|t| t == VEXP_SPECIAL_TAG);
    let on = tags.iter().any(|t| t == HEART_ON_TAG);
    if vexp && on { FLYING_SAVING } else { 0.0 }
}

/// `tenths` less a saving, with the fractions carried in `carry`: what is paid, and the carry after.
fn after_saving(tenths: u32, share: f32, carry: f32) -> (u32, f32) {
    let owed = carry + tenths as f32 * share;
    let off = (owed.floor() as u32).min(tenths);
    (tenths - off, owed - off as f32)
}

/// Takes `tenths` from `player`, when they have them all: less for a VEXP heart in heart flight.
pub fn take(host: &mut dyn ServerHost, player: u128, tenths: u32) -> bool {
    let share = saving(host, player);
    let carry = SAVED_CARRY.lock().ok().and_then(|c| c.get(&player).copied()).unwrap_or(0.0);
    let (tenths, carry) = if share > 0.0 { after_saving(tenths, share, carry) } else { (tenths, carry) };
    let Some(left) = of(host, player).checked_sub(tenths) else { return false };
    if !crate::vexp_rest::may_spend(host, player, tenths) {
        return false;
    }
    if share > 0.0 && let Ok(mut c) = SAVED_CARRY.lock() {
        c.insert(player, carry);
    }
    let taken = TENTHS.set(host, Holder::Player(player), left).is_ok();
    if taken {
        note(player, left);
    }
    taken
}

/// What a creative player holds while creative: more than anything could spend.
pub const CREATIVE_TENTHS: u32 = 10_000_000;

/// What a creative player had, kept to give back when they leave creative (-1: nothing kept).
static SAVED: AttachmentType<i32> = AttachmentType {
    namespace: "kappa_tech",
    name: "vexp_saved",
    default: || -1,
    codec: Some(AttachmentCodec { encode: encode_saved, decode: decode_saved }),
    copy_on_death: true,
    sync: false,
};

fn encode_saved(n: &i32) -> Result<Compound, AttachmentError> {
    Ok([("tenths".into(), Tag::Int(*n))].into())
}

fn decode_saved(data: &Compound) -> Result<i32, AttachmentError> {
    match data.get(&"tenths".into()) {
        Some(Tag::Int(n)) => Ok(*n),
        _ => Err(AttachmentError::Decode),
    }
}

/// The tenths a creative player gets back on leaving creative; none for one who isn't creative.
pub fn kept(host: &mut dyn ServerHost, player: u128) -> Option<u32> {
    if !matches!(host.player(player)?.game_mode(host), Some(mod_api::GameMode::Creative)) {
        return None;
    }
    let saved = SAVED.get_existing(host, Holder::Player(player)).ok().flatten().unwrap_or(-1);
    Some(earned(if saved < 0 { of(host, player) } else { saved as u32 }))
}

/// What of `tenths` a player can have come by themself: none of it when it is creative's fill, or
/// what is left of one after some spending. Nobody earns a million levels.
pub fn earned(tenths: u32) -> u32 {
    if tenths >= CREATIVE_TENTHS / 2 { 0 } else { tenths }
}

/// Each second: creative players' VEXP never runs out (topped up, so every mod that spends it
/// finds plenty); leaving creative gives back what they had before.
pub fn creative_tick(host: &mut dyn ServerHost) {
    for p in host.players().server_players() {
        let uuid = p.uuid();
        let holder = Holder::Player(uuid);
        let creative = matches!(p.game_mode(host), Some(mod_api::GameMode::Creative));
        let saved = SAVED.get_existing(host, holder).ok().flatten().unwrap_or(-1);
        if creative {
            if saved < 0 {
                let had = earned(of(host, uuid));
                let _ = SAVED.set(host, holder, i32::try_from(had).unwrap_or(i32::MAX));
            }
            if of(host, uuid) < CREATIVE_TENTHS && TENTHS.set(host, holder, CREATIVE_TENTHS).is_ok() {
                note(uuid, CREATIVE_TENTHS);
            }
        } else if saved >= 0 {
            let back = earned(saved as u32);
            if TENTHS.set(host, holder, back).is_ok() {
                note(uuid, back);
                let _ = SAVED.set(host, holder, -1);
            }
        } else if let had = of(host, uuid)
            && earned(had) != had
            && TENTHS.set(host, holder, 0).is_ok()
        {
            // Creative's, left behind in survival with nothing kept to give back.
            note(uuid, 0);
        }
    }
}

/// Of a price of `levels`, how many whole ones `tenths` covers.
pub fn covers(tenths: u32, levels: i32) -> i32 {
    levels.max(0).min(i32::try_from(tenths / LEVEL).unwrap_or(i32::MAX))
}

/// Pays what it can of a price of `levels`: how many it paid, the rest being for experience.
pub fn pay(host: &mut dyn ServerHost, player: u128, levels: i32) -> i32 {
    let part = covers(of(host, player), levels);
    if part > 0 && take(host, player, part as u32 * LEVEL) { part } else { 0 }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn creative_fill_is_nobodys_own() {
        assert_eq!(earned(CREATIVE_TENTHS), 0);
        assert_eq!(earned(CREATIVE_TENTHS - 5_000), 0);
        assert_eq!(earned(123_450), 123_450);
    }

    #[test]
    fn it_is_spent_before_experience() {
        assert_eq!(covers(0, 3), 0);
        assert_eq!(covers(9, 3), 0);
        assert_eq!(covers(25, 3), 2);
        assert_eq!(covers(400, 3), 3);
        assert_eq!(covers(400, 0), 0);
        assert_eq!(covers(400, -2), 0);
    }

    #[test]
    fn it_is_kept_as_other_mods_read_it() {
        let saved = encode(&225).unwrap();
        assert_eq!(saved.get(&"tenths".into()), Some(&Tag::Int(225)));
        assert_eq!(decode(&saved).unwrap(), 225);
        assert!(decode(&Compound::new()).is_err());
    }
}

#[cfg(test)]
mod saving_tests {
    use super::*;

    #[test]
    fn a_quarter_off_carried_across_spends() {
        let mut carry = 0.0;
        let mut paid = 0;
        for _ in 0..8 {
            let (p, c) = after_saving(1, FLYING_SAVING, carry);
            paid += p;
            carry = c;
        }
        assert_eq!(paid, 6);
        assert_eq!(after_saving(30, FLYING_SAVING, 0.0).0, 23);
        assert_eq!(after_saving(5, 0.0, 0.0).0, 5);
    }
}
