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

/// Alice Dolls' form, as Gensokyo Flight is told of it (`gensokyo_flight:boost`: the PE its
/// heart can spend now, and whether the player is in it), and the PE spent for it to take
/// (`gensokyo_flight:boost_spent`).
static GRANT: AttachmentType<(i32, bool)> = AttachmentType {
    namespace: "gensokyo_flight",
    name: "boost",
    default: || (0, false),
    codec: Some(AttachmentCodec { encode: encode_grant, decode: decode_grant }),
    copy_on_death: false,
    sync: false,
};

fn encode_grant(g: &(i32, bool)) -> Result<Compound, AttachmentError> {
    Ok([("pe".into(), Tag::Int(g.0)), ("on".into(), Tag::Byte(i8::from(g.1)))].into())
}

fn decode_grant(data: &Compound) -> Result<(i32, bool), AttachmentError> {
    match (data.get(&"pe".into()), data.get(&"on".into())) {
        (Some(Tag::Int(pe)), Some(Tag::Byte(on))) => Ok((*pe, *on != 0)),
        _ => Err(AttachmentError::Decode),
    }
}

static OWED: AttachmentType<f32> = AttachmentType {
    namespace: "gensokyo_flight",
    name: "boost_spent",
    default: || 0.0,
    codec: Some(AttachmentCodec { encode: encode_owed, decode: decode_owed }),
    copy_on_death: false,
    sync: false,
};

fn encode_owed(pe: &f32) -> Result<Compound, AttachmentError> {
    Ok([("pe".into(), Tag::Float(pe.to_bits()))].into())
}

fn decode_owed(data: &Compound) -> Result<f32, AttachmentError> {
    match data.get(&"pe".into()) {
        Some(Tag::Float(pe)) => Ok(f32::from_bits(*pe)),
        _ => Err(AttachmentError::Decode),
    }
}

/// What a spell card costs in that form, in PE, in place of levels.
pub const FORM_PE: i32 = 150;

/// In that form: `Some(true)` once [`FORM_PE`] is paid from its heart, `Some(false)` when it hasn't
/// that much; `None` out of it.
pub fn form_pay(host: &mut dyn ServerHost, player: u128) -> Option<bool> {
    let holder = Holder::Player(player);
    let (pe, on) = GRANT.get_existing(host, holder).ok().flatten()?;
    if !on {
        return None;
    }
    let owed = OWED.get_existing(host, holder).ok().flatten().unwrap_or(0.0);
    if pe as f32 - owed < FORM_PE as f32 {
        return Some(false);
    }
    Some(OWED.set(host, holder, owed + FORM_PE as f32).is_ok())
}

/// The whole levels `player` has.
pub fn levels(host: &mut dyn ServerHost, player: u128) -> i32 {
    i32::try_from(tenths(host, player) / LEVEL).unwrap_or(i32::MAX)
}

/// Takes `tenths` of a level from `player`, when they have them all, within the shared rest.
pub fn take_tenths(host: &mut dyn ServerHost, player: u128, tenths: u32) -> bool {
    let Some(left) = self::tenths(host, player).checked_sub(tenths) else { return false };
    crate::vexp_rest::may_spend(host, player, tenths) && TENTHS.set(host, Holder::Player(player), left).is_ok()
}

/// Takes `levels` from `player`, when they have them all.
pub fn take(host: &mut dyn ServerHost, player: u128, levels: i32) -> bool {
    let cost = levels.max(0) as u32 * LEVEL;
    let Some(left) = tenths(host, player).checked_sub(cost) else { return false };
    crate::vexp_rest::may_spend(host, player, cost) && TENTHS.set(host, Holder::Player(player), left).is_ok()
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
