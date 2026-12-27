//! A full heart's spare PE, everywhere: what it keeps filling goes into the FE of what the player
//! holds, or else into Kappa Tech's Virtual Experience. A heart with the VEXP special makes a
//! broom 10% faster while the rider has VEXP.

use std::collections::HashMap;
use std::sync::{LazyLock, Mutex};

use mod_api::{
    AttachmentCodec, AttachmentError, AttachmentType, AttributeModifier, AttributeOperation, Compound, Hand, Holder,
    HostTransaction, ItemPlace, ItemResource, ModifierLifetime, PlayerRef, ServerHost, Tag,
};

/// FE one PE is worth in a held item.
pub const FE_PER_PE: f32 = 400.0;
/// Tenths of a VEXP level one PE is worth.
pub const VEXP_PER_PE: f32 = 1.0;
/// Danmaku and spell cards strike up to this much harder, with a full heart.
pub const DANMAKU_FULL: f32 = 0.2;
/// A Danmaku heart's charge: up to this much harder, full.
pub const DANMAKU_HEART_FULL: f32 = 0.5;
/// A VEXP heart in heart flight makes this much more VEXP from spare PE.
pub const VEXP_FLYING: f32 = 1.5;
/// A VEXP heart's broom, faster by this share.
pub const BROOM: f64 = 0.1;
const BROOM_ID: &str = "gensokyo_flight_native:vexp_broom";
const BROOM_ATTRIBUTES: [&str; 2] = ["minecraft:movement_speed", "minecraft:flying_speed"];

static VEXP: AttachmentType<i32> = AttachmentType {
    namespace: "kappa_tech",
    name: "virtual_experience",
    default: || 0,
    codec: Some(AttachmentCodec { encode, decode }),
    copy_on_death: true,
    sync: false,
};

fn encode(tenths: &i32) -> Result<Compound, AttachmentError> {
    Ok([("tenths".into(), Tag::Int(*tenths))].into())
}

fn decode(data: &Compound) -> Result<i32, AttachmentError> {
    match data.get(&"tenths".into()) {
        Some(Tag::Int(n)) => Ok(*n),
        _ => Err(AttachmentError::Decode),
    }
}

static SPARE: LazyLock<Mutex<HashMap<u128, f32>>> = LazyLock::new(Default::default);
static BROOMS: LazyLock<Mutex<HashMap<u128, u32>>> = LazyLock::new(Default::default);

pub fn vexp(host: &mut dyn ServerHost, player: u128) -> i32 {
    VEXP.get_existing(host, Holder::Player(player)).ok().flatten().unwrap_or(0)
}

/// The share danmaku strikes harder for a heart this full: far more for a Danmaku heart.
pub fn danmaku_share(pe: f32, max: f32, danmaku_heart: bool) -> f32 {
    let full = if danmaku_heart { DANMAKU_HEART_FULL } else { DANMAKU_FULL };
    if max <= 0.0 { 0.0 } else { full * (pe / max).clamp(0.0, 1.0) }
}

/// Where `spare` PE goes: FE first, as much as `room` FE takes, then whole PE to VEXP.
/// (PE to FE, tenths of VEXP, PE kept.)
pub fn split(spare: f32, room: f32, vexp_flying: bool) -> (f32, i32, f32) {
    let to_fe = (room / FE_PER_PE).min(spare).max(0.0);
    let left = spare - to_fe;
    let per = if vexp_flying { VEXP_PER_PE * VEXP_FLYING } else { VEXP_PER_PE };
    let tenths = (left * per + 1.0e-4).floor();
    (to_fe, tenths as i32, (left - tenths / per).max(0.0))
}

/// One second of a heart: `full`, filling at `rate` PE a second.
pub fn second(host: &mut dyn ServerHost, player: u128, full: bool, rate: f32, vexp_flying: bool) {
    let Ok(mut s) = SPARE.lock() else { return };
    if !full {
        s.remove(&player);
        return;
    }
    let spare = s.get(&player).copied().unwrap_or(0.0) + rate;
    drop(s);
    let fe = (spare * FE_PER_PE) as u32;
    let put = charge_hands(host, player, fe) as f32;
    let (_, tenths, kept) = split(spare, put, vexp_flying);
    if tenths > 0 {
        let have = vexp(host, player);
        let _ = VEXP.set(host, Holder::Player(player), have.saturating_add(tenths));
    }
    SPARE.lock().ok().map(|mut s| s.insert(player, kept));
}

fn charge_hands(host: &mut dyn ServerHost, player: u128, fe: u32) -> u32 {
    let mut left = fe;
    for hand in [Hand::Main, Hand::Off] {
        if left == 0 {
            break;
        }
        let place = ItemPlace::PlayerHand { player, hand };
        let Some(stack) = place.stack(host) else { continue };
        if stack.count() != 1 {
            continue;
        }
        let put = host
            .transaction(|host, tx| {
                let scratch = host.scratch_stack(tx, stack.clone()).ok().flatten().ok_or(())?;
                let energy = scratch.capability(host, &mod_api::ITEM_ENERGY).ok_or(())?;
                let put = energy.insert(host, tx, left);
                drop(energy);
                if put == 0 {
                    return Err(());
                }
                let charged = host.scratch_take(tx, &scratch).ok_or(())?;
                if place.extract(host, tx, &ItemResource::of(&stack), 1) != 1
                    || place.insert(host, tx, &ItemResource::of(&charged), 1) != 1
                {
                    return Err(());
                }
                Ok::<_, ()>(put)
            })
            .unwrap_or(0);
        left -= put.min(left);
    }
    fe - left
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
    fn fe_first_then_vexp() {
        assert_eq!(split(3.0, 400.0, false), (1.0, 2, 0.0));
        assert_eq!(split(2.5, 0.0, false), (0.0, 2, 0.5));
        let (_, t, kept) = split(2.0, 0.0, true);
        assert_eq!(t, 3);
        assert!(kept.abs() < 1e-3);
        assert_eq!(split(1.0, 10_000.0, false), (1.0, 0, 0.0));
    }

    #[test]
    fn a_fuller_heart_strikes_harder() {
        assert_eq!(danmaku_share(0.0, 20.0, false), 0.0);
        assert!((danmaku_share(20.0, 20.0, true) - DANMAKU_HEART_FULL).abs() < 1e-6);
        assert!((danmaku_share(10.0, 20.0, false) - 0.1).abs() < 1e-6);
        assert!((danmaku_share(40.0, 20.0, false) - DANMAKU_FULL).abs() < 1e-6);
    }
}
