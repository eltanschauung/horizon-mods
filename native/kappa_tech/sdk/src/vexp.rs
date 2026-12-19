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

/// Gives `player` `levels`: whether they got them (not when they are not here).
pub fn give(host: &mut dyn ServerHost, player: u128, levels: u32) -> bool {
    if host.player(player).is_none() {
        return false;
    }
    let now = of(host, player).saturating_add(levels.saturating_mul(LEVEL)).min(i32::MAX as u32);
    let given = TENTHS.set(host, Holder::Player(player), now).is_ok();
    if given {
        note(player, now);
    }
    given
}

/// Takes `tenths` from `player`, when they have them all.
pub fn take(host: &mut dyn ServerHost, player: u128, tenths: u32) -> bool {
    let Some(left) = of(host, player).checked_sub(tenths) else { return false };
    let taken = TENTHS.set(host, Holder::Player(player), left).is_ok();
    if taken {
        note(player, left);
    }
    taken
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
