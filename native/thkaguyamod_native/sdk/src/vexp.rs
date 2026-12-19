//! Kappa Tech's Virtual Experience (VEXP), kept with each player as an attachment it shares with
//! other mods: `kappa_tech:virtual_experience`, a compound with the one int `tenths` (of a level).
//! Without Kappa Tech nobody has any, and nothing here does anything.

use mod_api::{AttachmentCodec, AttachmentError, AttachmentType, Compound, Holder, ServerHost, Tag};

/// The tenths of a level in one.
const LEVEL: u32 = 10;

static TENTHS: AttachmentType<u32> = AttachmentType {
    namespace: "kappa_tech",
    name: "virtual_experience",
    default: || 0,
    codec: Some(AttachmentCodec { encode, decode }),
    copy_on_death: true,
    sync: false,
};

fn encode(tenths: &u32) -> Result<Compound, AttachmentError> {
    Ok([(
        "tenths".into(),
        Tag::Int(i32::try_from(*tenths).unwrap_or(i32::MAX)),
    )]
    .into())
}

fn decode(data: &Compound) -> Result<u32, AttachmentError> {
    match data.get(&"tenths".into()) {
        Some(Tag::Int(n)) if *n >= 0 => Ok(*n as u32),
        _ => Err(AttachmentError::Decode),
    }
}

fn tenths(host: &mut dyn ServerHost, player: u128) -> u32 {
    TENTHS
        .get_existing(host, Holder::Player(player))
        .ok()
        .flatten()
        .unwrap_or(0)
}

/// The whole levels `player` has.
pub fn levels(host: &mut dyn ServerHost, player: u128) -> i32 {
    i32::try_from(tenths(host, player) / LEVEL).unwrap_or(i32::MAX)
}

/// Takes `levels` from `player`, when they have them all.
pub fn take(host: &mut dyn ServerHost, player: u128, levels: i32) -> bool {
    let cost = levels.max(0) as u32 * LEVEL;
    tenths(host, player)
        .checked_sub(cost)
        .is_some_and(|left| TENTHS.set(host, Holder::Player(player), left).is_ok())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_is_read_as_kappa_tech_writes_it() {
        let saved: Compound = [("tenths".into(), Tag::Int(225))].into();
        assert_eq!(decode(&saved).unwrap(), 225);
        assert_eq!(encode(&225).unwrap(), saved);
        assert!(decode(&Compound::new()).is_err());
    }
}
