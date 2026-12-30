//! What a heart does besides flying: danmaku strikes harder from a fuller one, its steps are paid in
//! Kappa Tech's Virtual Experience or experience, and one with the VEXP special makes a broom 10%
//! faster while the rider has VEXP. A full heart makes nothing: neither VEXP nor FE.

use std::collections::HashMap;
use std::sync::{LazyLock, Mutex};

use mod_api::{
    AttachmentCodec, AttachmentError, AttachmentType, AttributeModifier, AttributeOperation, Compound, Holder,
    ModifierLifetime, PlayerRef, ServerHost, Tag,
};

/// Danmaku and spell cards strike up to this much harder, with a full heart.
pub const DANMAKU_FULL: f32 = 0.2;
/// A Danmaku heart's charge: up to this much harder, full.
pub const DANMAKU_HEART_FULL: f32 = 0.5;
/// A VEXP heart's broom, faster by this share.
pub const BROOM: f64 = 0.1;
const BROOM_ID: &str = "gensokyo_flight_native:vexp_broom";
const BROOM_ATTRIBUTES: [&str; 2] = ["minecraft:movement_speed", "minecraft:flying_speed"];

/// The same type as in the mods it is shared with: the game keeps a value as whoever reads it first
/// has it, and refuses it to any other type.
static VEXP: AttachmentType<u32> = AttachmentType {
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

static BROOMS: LazyLock<Mutex<HashMap<u128, u32>>> = LazyLock::new(Default::default);

pub fn vexp(host: &mut dyn ServerHost, player: u128) -> i32 {
    VEXP.get_existing(host, Holder::Player(player)).ok().flatten().map_or(0, |n| i32::try_from(n).unwrap_or(i32::MAX))
}

/// A step of a VEXP heart's charging: a tenth of a VEXP level, within the shared rest, or half that
/// in experience. False when the player has neither.
pub fn pay_step(host: &mut dyn ServerHost, p: PlayerRef, flying: bool) -> bool {
    let holder = Holder::Player(p.uuid());
    let have = vexp(host, p.uuid());
    // A VEXP heart in heart flight is spared the rest, as everywhere.
    if have >= 1 && (flying || crate::vexp_rest::may_spend(host, p.uuid(), 1)) && VEXP.set(host, holder, have as u32 - 1).is_ok() {
        return true;
    }
    let Some(xp) = p.experience(host) else { return false };
    let need = p.xp_needed_for_next_level(host).unwrap_or(7).max(1) as f32;
    let (have, cost) = (xp.progress * need, step_points(need));
    if have >= cost {
        p.set_experience_points(host, (have - cost).round() as i32)
    } else if xp.level > 0 {
        let below = p.set_experience_levels(host, xp.level - 1);
        let need = p.xp_needed_for_next_level(host).unwrap_or(7).max(1) as f32;
        below && p.set_experience_points(host, (need + have - cost).max(0.0) as i32)
    } else {
        false
    }
}

/// Whether the player has VEXP or experience at all.
pub fn has(host: &mut dyn ServerHost, p: PlayerRef) -> bool {
    vexp(host, p.uuid()) >= 1 || p.experience(host).is_some_and(|x| x.level > 0 || x.progress > 0.0)
}

/// A twentieth of a level that takes `need` points, a point at least.
fn step_points(need: f32) -> f32 {
    (need * 0.05).ceil().max(1.0)
}

/// The share danmaku strikes harder for a heart this full: far more for a Danmaku heart.
pub fn danmaku_share(pe: f32, max: f32, danmaku_heart: bool) -> f32 {
    let full = if danmaku_heart { DANMAKU_HEART_FULL } else { DANMAKU_FULL };
    if max <= 0.0 { 0.0 } else { full * (pe / max).clamp(0.0, 1.0) }
}

/// A VEXP heart riding a broom with VEXP to spend: the broom 10% faster.
pub fn broom(host: &mut dyn ServerHost, p: PlayerRef, vexp_heart: bool) {
    let uuid = p.uuid();
    let ride = p.entity().root_vehicle(host).filter(|v| v.id() != p.entity().id());
    let broom = ride.filter(|v| v.kind(host).is_some_and(|k| k.id(host).contains("broom")));
    let wanted = broom.filter(|_| vexp_heart && vexp(host, uuid) > 0).map(|b| b.id());
    let had = BROOMS.lock().ok().and_then(|b| b.get(&uuid).copied());
    if had == wanted {
        return;
    }
    let Some(id) = mod_api::Identifier::parse_namespaced(BROOM_ID) else { return };
    if let Some(old) = had.and_then(|e| host.entity(e)).and_then(|e| host.living(e)) {
        for a in BROOM_ATTRIBUTES {
            let _ = old.remove_attribute_modifier(host, a, &id);
        }
    }
    if let Some(new) = wanted.and_then(|e| host.entity(e)).and_then(|e| host.living(e)) {
        for a in BROOM_ATTRIBUTES {
            let m = AttributeModifier::new(id.clone(), BROOM, AttributeOperation::AddMultipliedBase);
            let _ = new.add_attribute_modifier(host, a, m, ModifierLifetime::Transient);
        }
    }
    BROOMS.lock().ok().map(|mut b| match wanted {
        Some(e) => b.insert(uuid, e),
        None => b.remove(&uuid),
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_step_costs_a_twentieth_of_a_level() {
        assert_eq!((step_points(7.0), step_points(100.0)), (1.0, 5.0));
    }

    #[test]
    fn a_fuller_heart_strikes_harder() {
        assert_eq!(danmaku_share(0.0, 20.0, false), 0.0);
        assert!((danmaku_share(20.0, 20.0, true) - DANMAKU_HEART_FULL).abs() < 1e-6);
        assert!((danmaku_share(10.0, 20.0, false) - 0.1).abs() < 1e-6);
        assert!((danmaku_share(40.0, 20.0, false) - DANMAKU_FULL).abs() < 1e-6);
    }
}
