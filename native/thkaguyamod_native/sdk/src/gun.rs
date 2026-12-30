//! Reisen's gun. Only Reisen (Lunatic tags her `gensokyo_flight.perk.reisen`) can fire it, or
//! anyone in creative. It
//! holds few shots and gets them back by itself, one every few seconds, wherever it is carried.
//! It runs dry rather than breaking. Its enchantments:
//!
//! Through its scope (`scope`) its shots are smaller, stronger and go further.
//!
//! - Quick Charge: fires sooner after each shot.
//! - Multishot: two more bullets.
//! - Piercing: each level a quarter more damage.
//! - Unbreaking: shots that cost no charge, as on any tool. Mending repairs it from experience.
//! - Soulbound (Lunatic, as she starts with it): kept through death, never left in a grave.

use std::collections::HashMap;
use std::sync::{LazyLock, Mutex};
use std::time::{Duration, Instant};

use mod_api::{Hand, HostTransaction, ItemPlace, ItemStack, ServerHost, Text};

use crate::fire_now;
use crate::items::{cooled, sound};
use crate::sdk::{Caster, SpellHost};
use crate::items::color;
use crate::shot::{form, shot_full};
use crate::vec::V3;

pub const GUN: &str = "lunatic:reisen_gun";
/// Its shots when full; the item's `max_damage`. It never goes past one short of this.
pub const SHOTS: u32 = 64;
/// Charge each shot uses.
pub const SHOT_COST: u32 = 2;
/// The gun's bullets: unlike other danmaku they hit passive mobs too.
static OURS: std::sync::LazyLock<std::sync::Mutex<std::collections::HashSet<u32>>> = std::sync::LazyLock::new(Default::default);

/// Whether shot `id` is one of the gun's, which hit anything alive.
pub fn hits_anything(id: u32) -> bool {
    OURS.lock().is_ok_and(|o| o.contains(&id))
}
/// One shot comes back this often.
const RECHARGE: Duration = Duration::from_secs(4);
const REISEN_TAG: &str = "gensokyo_flight.perk.reisen";
const QUICK_CHARGE: &str = "minecraft:quick_charge";
const MULTISHOT: &str = "minecraft:multishot";
const PIERCING: &str = "minecraft:piercing";
const UNBREAKING: &str = "minecraft:unbreaking";

/// Experience a shot costs, in levels: far less than the other character weapons, as it reloads.
pub const SHOT_LEVELS: f32 = 0.02;
/// VEXP pays twice the experience price, a tenth of a level at a time.
const VEXP_RATE: f32 = 2.0;
/// Each player's experience owed for shots, in levels, paid once it reaches a VEXP tenth's worth.
static OWED: LazyLock<Mutex<HashMap<u128, f32>>> = LazyLock::new(|| Mutex::new(HashMap::new()));

/// Levels of experience one VEXP tenth pays for.
pub fn tenth_buys() -> f32 {
    0.1 / VEXP_RATE
}

/// How many prices were paid since the start: the wear of a weapon goes by it.
static PAID: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

pub fn paid() -> u64 {
    PAID.load(std::sync::atomic::Ordering::Relaxed)
}

/// Takes `levels` of experience, or VEXP at double, a tenth at a time as they add up.
pub fn pay(host: &mut dyn ServerHost, p: &Caster, levels: f32) -> bool {
    let done = take(host, p, levels);
    if done {
        PAID.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    }
    done
}

fn take(host: &mut dyn ServerHost, p: &Caster, levels: f32) -> bool {
    if p.free {
        return true;
    }
    let owed = OWED.lock().ok().and_then(|o| o.get(&p.uuid).copied()).unwrap_or(0.0) + levels * crate::wriggle::price(p.entity_id as u32);
    if owed < tenth_buys() {
        OWED.lock().ok().map(|mut o| o.insert(p.uuid, owed));
        return true;
    }
    let paid = crate::vexp::take_tenths(host, p.uuid, 1) || {
        let Some(player) = host.player(p.uuid) else { return false };
        let need = player.xp_needed_for_next_level(host).unwrap_or(7).max(1) as f32;
        let have = p.xp_progress * need;
        let cost = (tenth_buys() * need).ceil().max(1.0);
        if have >= cost {
            player.set_experience_points(host, (have - cost) as i32)
        } else if p.xp_level > 0 {
            player.set_experience_levels(host, p.xp_level - 1)
                && player.set_experience_points(host, (have + need - cost).max(0.0) as i32)
        } else {
            false
        }
    };
    if paid {
        OWED.lock().ok().map(|mut o| o.insert(p.uuid, owed - tenth_buys()));
    }
    paid
}

static LAST: LazyLock<Mutex<HashMap<u128, Instant>>> = LazyLock::new(|| Mutex::new(HashMap::new()));

/// How it fires with these enchantment levels: the wait after a shot, the bullets and their damage.
pub fn shape(quick: u32, multi: u32, pierce: u32) -> (Duration, u32, f32) {
    let wait = 450u64.saturating_sub(100 * u64::from(quick.min(3))).max(150);
    let bullets = 3 + if multi > 0 { 2 } else { 0 };
    (Duration::from_millis(wait), bullets, 4.0 * (1.0 + 0.25 * pierce.min(4) as f32))
}

/// Whether a shot costs charge, with Unbreaking `level` and a roll in 0..1.
pub fn costs(level: u32, roll: f32) -> bool {
    roll < 1.0 / (level as f32 + 1.0)
}

/// Whether the gun is out of charge at `damage`.
pub fn dry(damage: u32) -> bool {
    damage + 1 >= SHOTS
}

fn held(host: &mut dyn ServerHost, p: &Caster) -> Option<(Hand, ItemStack)> {
    [Hand::Main, Hand::Off].into_iter().find_map(|hand| {
        let stack = (ItemPlace::PlayerHand { player: p.uuid, hand }).stack(host)?;
        (crate::moved::id(host, &stack) == GUN).then_some((hand, stack))
    })
}

pub fn is_reisen(host: &dyn ServerHost, me: u32) -> bool {
    host.entity(me).and_then(|e| e.tags(host)).is_some_and(|t| t.iter().any(|t| t == REISEN_TAG))
}

pub fn fire(host: &mut dyn ServerHost, p: &Caster, from: V3, look: V3, me: u32) {
    let Some((hand, stack)) = held(host, p) else { return };
    if p.game_mode != 1 && !is_reisen(host, me) {
        if cooled(p.uuid, "reisen_gun_who", Duration::from_secs(2)) {
            host.action_bar(p.uuid, Text::literal("Only Reisen can fire this"));
        }
        return;
    }
    if dry(stack.damage()) {
        if cooled(p.uuid, "reisen_gun_dry", Duration::from_secs(2)) {
            host.action_bar(p.uuid, Text::literal("Out of charge: it comes back by itself"));
            sound(host, p, "minecraft:block.dispenser.fail", 1.6);
        }
        return;
    }
    let level = |host: &mut dyn ServerHost, id| crate::enchants::level(host, &stack, id);
    let (wait, bullets, damage) = shape(level(host, QUICK_CHARGE), level(host, MULTISHOT), level(host, PIERCING));
    if !cooled(p.uuid, "reisen_gun", wait) {
        return;
    }
    if p.game_mode != 1 && !pay(host, p, SHOT_LEVELS) {
        if cooled(p.uuid, "reisen_gun_xp", Duration::from_secs(2)) {
            host.action_bar(p.uuid, Text::literal("Needs experience or VEXP"));
        }
        return;
    }
    let scoped = hand == Hand::Main && crate::scope::scoped(p.uuid);
    let (size, damage, life) = if scoped {
        // Flight's full charge is a half more, five of the tenths it tells.
        let charge = crate::iku::charged(host, me) as f32 * 2.0;
        (0.35 * crate::scope::SIZE, damage * crate::scope::harder(charge), crate::scope::LIFE)
    } else {
        (0.35, damage, 40)
    };
    let _enchants = crate::enchants::scope(host, p, GUN);
    let ids = fire_now(&p.dimension, me, |f| {
        for i in 0..bullets {
            let d = shot_full(form::RICE, color::RED, size, damage, i as i32 * 2, life, 0);
            f.shot(from, look, 0.0, 2.2, 2.6, 0.0, V3::ZERO, d);
        }
    });
    if let Ok(mut o) = OURS.lock() {
        if o.len() > 4096 {
            o.clear();
        }
        o.extend(ids);
    }
    sound(host, p, "minecraft:item.crossbow.shoot", 1.6);
    let creative = p.free || p.game_mode == 1;
    let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.subsec_nanos());
    let roll = (nanos.wrapping_mul(2654435761) ^ p.uuid as u32) as f32 / u32::MAX as f32;
    if creative || !costs(level(host, UNBREAKING), roll) {
        return;
    }
    let place = ItemPlace::PlayerHand { player: p.uuid, hand };
    let _ = host.transaction(|host, tx| {
        if place.stack(host).as_ref() != Some(&stack) {
            return Err(());
        }
        place.edit(host, tx, |s| s.set_damage((stack.damage() + SHOT_COST).min(SHOTS - 1))).then_some(()).ok_or(())
    });
}

/// From the inventory tick: a carried gun gets a shot back now and then.
pub fn recharge(host: &mut dyn ServerHost, slot: i32) {
    let Some(player) = host.players().acting_player() else { return };
    let place = ItemPlace::PlayerSlot { player: player.uuid(), slot };
    let Some(stack) = place.stack(host) else { return };
    if crate::moved::id(host, &stack) != GUN || stack.damage() == 0 {
        return;
    }
    let now = Instant::now();
    {
        let Ok(mut last) = LAST.lock() else { return };
        let at = last.entry(player.uuid()).or_insert(now);
        if now.duration_since(*at) < RECHARGE {
            return;
        }
        *at = now;
    }
    let _ = host.transaction(|host, tx| {
        place.edit(host, tx, |s| s.set_damage(stack.damage().saturating_sub(1))).then_some(()).ok_or(())
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn enchantments_make_it_better() {
        assert_eq!(shape(0, 0, 0), (Duration::from_millis(450), 3, 4.0));
        assert_eq!(shape(3, 1, 4), (Duration::from_millis(150), 5, 8.0));
        assert!(costs(0, 0.99));
        assert!(!costs(3, 0.5));
    }

    #[test]
    fn it_runs_dry_one_short_of_breaking() {
        assert!(!dry(0));
        assert!(!dry(SHOTS - 2));
        assert!(dry(SHOTS - 1));
    }
}
