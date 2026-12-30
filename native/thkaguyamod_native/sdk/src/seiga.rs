//! Seiga's Jiang Shi Danmaku (Lunatic's Magic page asks for it with [`FIRE_TAG`]): a fan of
//! talismans, weak on most things and strong on the zombie kinds. A zombie it kills gets up again
//! as her jiang shi, which follows her and fights for her until the next turn of day or night.

use std::collections::{HashMap, HashSet};
use std::sync::{LazyLock, Mutex};

use mod_api::{Host, ServerHost, Text};

use crate::items::{color, sound};
use crate::sdk::{Caster, SpellHost};
use crate::shot::{form, shot_full};
use crate::vec::{V3, angle, v3};

pub const FIRE_TAG: &str = "thkaguyamod.seiga_fire";
/// Kept by Gensokyo Flight on a player whose heart can pay a shot's PE; the shot asks it to pay
/// with [`PE_SPEND_TAG`].
const PE_READY_TAG: &str = "gensokyo_flight.pe_ready";
const PE_SPEND_TAG: &str = "gensokyo_flight.pe_spend";
/// Whole PE in the heart, and a price in tenths of PE to take from it.
const PE_LEVEL_TAG: &str = "gensokyo_flight.pe_level.";
const PE_COST_TAG: &str = "gensokyo_flight.pe_cost.";
const SPELL_PE: i32 = 5;
const AWAKE_TAG: &str = "gensokyo_flight.heart_awake";
/// What a full charge adds with an awake heart, as Gensokyo Flight's own charge does.
const AWAKE_CHARGE: f32 = 0.5;
pub const RAISED_TAG: &str = "thkaguyamod.jiangshi";
pub(crate) const OWNER_TAG: &str = "thkaguyamod.jiangshi_of.";
const DAY_TAG: &str = "thkaguyamod.jiangshi_day";
const NIGHT_TAG: &str = "thkaguyamod.jiangshi_night";

const SHOTS: i32 = 5;
const SPREAD: f32 = 9.0;
const DAMAGE: f32 = 2.0;
const ZOMBIE_TIMES: f32 = 3.0;
const PE_BONUS: f32 = 1.05;
/// VEXP tenths a cast costs: 0.4 levels at VEXP's double rate.
const TENTHS: u32 = 8;
const LEVELS: f32 = 0.4;
/// Hunger put on per cast: 0.25 exhaustion a tick for 8 ticks, half a food point.
const HUNGER: (u8, i32) = (49, 8);
const EXHAUSTION_PER_TICK: f32 = 0.5;
const ZOMBIES: [&str; 6] =
    ["minecraft:zombie", "minecraft:husk", "minecraft:drowned", "minecraft:zombie_villager", "minecraft:zombified_piglin", ZOGLIN];
const ZOGLIN: &str = "minecraft:zoglin";
/// What a zoglin of hers hits for as it runs a foe down; Yoshika's hit harder.
const ZOGLIN_BITE: f32 = 6.0;
const MAX_RAISED: usize = 6;
const MARK_TICKS: u64 = 40;
const GUARD: f64 = 16.0;
const FOLLOW: f64 = 5.0;
const CALL_BACK: f64 = 32.0;

static OURS: LazyLock<Mutex<HashSet<u32>>> = LazyLock::new(Default::default);
/// Zombies her talismans struck: by whom (entity id), and when.
static MARKED: LazyLock<Mutex<HashMap<u32, (u32, u64)>>> = LazyLock::new(Default::default);
static TAMED: LazyLock<Mutex<HashSet<u32>>> = LazyLock::new(Default::default);
/// Jiang shi seen last second, and whose.
static RAISED: LazyLock<Mutex<HashMap<u32, u128>>> = LazyLock::new(Default::default);
static TICK: Mutex<u64> = Mutex::new(0);
/// Online players' entity ids, for the damage hook, which can't read uuids.
static PLAYER_IDS: LazyLock<Mutex<HashMap<u128, u32>>> = LazyLock::new(Default::default);

pub fn is_zombie(kind: &str) -> bool {
    ZOMBIES.contains(&kind)
}

pub(crate) fn has_tag(host: &dyn Host, id: u32, tag: &str) -> bool {
    host.entity(id).and_then(|e| e.tags(host)).is_some_and(|t| t.iter().any(|t| t == tag))
}

fn owner_of(host: &dyn Host, id: u32) -> Option<u128> {
    let tags = host.entity(id)?.tags(host)?;
    if !tags.iter().any(|t| t == RAISED_TAG) {
        return None;
    }
    tags.iter().find_map(|t| t.strip_prefix(OWNER_TAG)).and_then(|u| u128::from_str_radix(u, 16).ok())
}

/// A shot's damage on `kind`, marking a zombie struck by one of hers.
pub fn on_hit(shot: u32, owner: u32, victim: u32, kind: &str, damage: f32) -> f32 {
    if !OURS.lock().is_ok_and(|o| o.contains(&shot)) || !is_zombie(kind) {
        return damage;
    }
    let now = TICK.lock().map_or(0, |t| *t);
    MARKED.lock().ok().map(|mut m| m.insert(victim, (owner, now)));
    damage * ZOMBIE_TIMES
}

/// A level and the way to the next, less `levels`; none when that is more than there is.
fn less(level: i32, progress: f32, levels: f32) -> Option<(i32, f32)> {
    let left = level as f32 + progress - levels;
    (left >= 0.0).then(|| (left.floor() as i32, left.fract()))
}

/// Pays `levels` of experience, or first `tenths` of VEXP; creative pays nothing.
pub(crate) fn pay_levels(host: &mut dyn ServerHost, p: &Caster, tenths: u32, levels: f32) -> bool {
    let price = crate::wriggle::price(p.entity_id as u32);
    let (tenths, levels) = ((tenths as f32 * price).ceil() as u32, levels * price);
    if p.free || p.game_mode == 1 || crate::vexp::take_tenths(host, p.uuid, tenths) {
        return true;
    }
    let Some(player) = host.player(p.uuid) else { return false };
    if levels >= 1.0 {
        let Some((level, progress)) = less(p.xp_level, p.xp_progress, levels) else { return false };
        let paid = player.set_experience_levels(host, level);
        let need = player.xp_needed_for_next_level(host).unwrap_or(7) as f32;
        return paid && player.set_experience_points(host, (progress * need) as i32);
    }
    let need = player.xp_needed_for_next_level(host).unwrap_or(7).max(1) as f32;
    let have = p.xp_progress * need;
    let cost = (levels * need).ceil().max(1.0);
    if have >= cost {
        player.set_experience_points(host, (have - cost) as i32)
    } else if p.xp_level > 0 {
        player.set_experience_levels(host, p.xp_level - 1) && player.set_experience_points(host, (have + need - cost).max(0.0) as i32)
    } else {
        false
    }
}

fn fire(host: &mut dyn ServerHost, p: &Caster) {
    let me = p.entity_id as u32;
    if !pay_levels(host, p, TENTHS, LEVELS) {
        host.action_bar(p.uuid, Text::literal("Needs experience or VEXP"));
        return;
    }
    if p.game_mode != 1 {
        hunger(host, p, HUNGER.1);
    }
    let damage = DAMAGE * spell_boost(host, me);
    let from = V3::from_array(p.position) + v3(0.0, f64::from(p.eye_height), 0.0) + angle(p.yaw, p.pitch) * 0.8;
    let ids = crate::fire_now(&p.dimension, me, |f| {
        for i in 0..SHOTS {
            let yaw = p.yaw + (i - SHOTS / 2) as f32 * SPREAD;
            let d = shot_full(form::TALISMAN, color::BLUE, 0.3, damage, 0, 60, 0);
            f.shot(from, angle(yaw, p.pitch), 0.0, 1.4, 1.8, 0.0, V3::ZERO, d);
        }
    });
    if let Ok(mut o) = OURS.lock() {
        if o.len() > 4096 {
            o.clear();
        }
        o.extend(ids);
    }
    sound(host, p, "minecraft:entity.evoker.cast_spell", 1.3);
}

/// A zombie her talisman struck has died: up it gets, as her jiang shi.
pub fn died(host: &mut dyn ServerHost, id: u32, kind: &str) {
    let Some((owner, _)) = MARKED.lock().ok().and_then(|mut m| m.remove(&id)) else { return };
    let Some(owner_e) = host.entity(owner) else { return };
    let Some(uuid) = owner_e.uuid(host) else { return };
    let (Some(e), Some(level)) = (host.entity(id), owner_e.level(host)) else { return };
    let Some(at) = e.position(host) else { return };
    let dimension = level.dimension_id().to_owned();
    let mine = level
        .entities_in(host, at.map(|v| v - 96.0), at.map(|v| v + 96.0))
        .unwrap_or_default()
        .into_iter()
        .filter(|r| owner_of(host, r.id()) == Some(uuid))
        .count();
    if mine >= MAX_RAISED {
        host.action_bar(uuid, Text::literal("You can't hold more jiang shi"));
        return;
    }
    let Some(new) = host.summon(&dimension, kind, at, Default::default()) else { return };
    let day = level.day_time(host).is_some_and(is_day);
    if let Some(r) = host.entity(new) {
        let _ = r.add_tag(host, RAISED_TAG);
        let _ = r.add_tag(host, &format!("{OWNER_TAG}{uuid:x}"));
        let _ = r.add_tag(host, if day { DAY_TAG } else { NIGHT_TAG });
    }
    // Friends from its first tick.
    if let Ok(mut r) = RAISED.lock() {
        r.insert(new, uuid);
    }
    host.action_bar(uuid, Text::literal("A jiang shi rises for you"));
}

/// Hunger put on: 0.25 exhaustion a tick for `ticks`.
/// Food a spell costs, as exhaustion on the server's own food bar (saturation first, four a food
/// point): half an exhaustion for each of the `ticks` the old Hunger cost ran.
pub(crate) fn hunger(host: &mut dyn ServerHost, p: &Caster, ticks: i32) {
    if p.free {
        return;
    }
    if let Some(player) = host.player(p.uuid) {
        let _ = player.add_exhaustion(host, EXHAUSTION_PER_TICK * ticks.max(1) as f32);
    }
}

/// A weapon hit's damage factor: 5% more, for 0.5 PE Gensokyo Flight takes, when her heart has it.
pub(crate) fn pe_boost(host: &mut dyn ServerHost, me: u32) -> f32 {
    if !has_tag(host, me, PE_READY_TAG) {
        return 1.0;
    }
    if let Some(e) = host.entity(me) {
        let _ = e.add_tag(host, PE_SPEND_TAG);
    }
    PE_BONUS
}

/// A spell's damage factor: 5% more, for [`SPELL_PE`] PE, when her heart holds that much.
pub(crate) fn spell_boost(host: &mut dyn ServerHost, me: u32) -> f32 {
    let Some(e) = host.entity(me) else { return 1.0 };
    if !affords(&e.tags(host).unwrap_or_default()) {
        return 1.0;
    }
    let _ = e.add_tag(host, &format!("{PE_COST_TAG}{}", SPELL_PE * 10));
    PE_BONUS
}

fn affords(tags: &[String]) -> bool {
    tags.iter().find_map(|t| t.strip_prefix(PE_LEVEL_TAG)?.parse::<i32>().ok()).is_some_and(|pe| pe >= SPELL_PE)
}

/// What `share` of a full charge (0 to 1) makes of its damage: more only with an awake heart.
pub(crate) fn charge_boost(host: &dyn ServerHost, me: u32, share: f32) -> f32 {
    if share > 0.0 && has_tag(host, me, AWAKE_TAG) { charged_by(share) } else { 1.0 }
}

fn charged_by(share: f32) -> f32 {
    1.0 + AWAKE_CHARGE * share.clamp(0.0, 1.0)
}

fn is_day(time: i64) -> bool {
    time.rem_euclid(24000) < 13000
}

/// Each tick: casts asked for; each second, every jiang shi near its owner minds her.
pub fn tick(host: &mut dyn ServerHost) {
    let now = TICK.lock().map_or(0, |mut t| {
        *t += 1;
        *t
    });
    let casters = host.casters();
    if let Ok(mut ids) = PLAYER_IDS.lock() {
        ids.clear();
        ids.extend(casters.iter().map(|p| (p.uuid, p.entity_id as u32)));
    }
    for p in casters {
        if has_tag(host, p.entity_id as u32, FIRE_TAG) {
            if let Some(e) = host.entity(p.entity_id as u32) {
                let _ = e.remove_tag(host, FIRE_TAG);
            }
            fire(host, &p);
        }
    }
    if now % 20 != 0 {
        return;
    }
    MARKED.lock().ok().map(|mut m| m.retain(|_, (_, at)| now - *at <= MARK_TICKS));
    let mut seen = HashMap::new();
    for p in host.casters() {
        let Some(me) = host.entity(p.entity_id as u32) else { continue };
        let Some(level) = me.level(host) else { continue };
        let at = p.position;
        let day = level.day_time(host).is_some_and(is_day);
        let near = level.entities_in(host, at.map(|v| v - 64.0), at.map(|v| v + 64.0)).unwrap_or_default();
        let foe = near
            .iter()
            .filter(|f| owner_of(host, f.id()).is_none() && f.id() != me.id())
            .filter(|f| {
                f.classification(host) == Some(mod_api::MobCategory::Monster)
                    || f.kind(host).is_some_and(|k| k.id(host).starts_with("thmobs:"))
            })
            .filter(|f| host.living(**f).and_then(|l| l.health(host)).is_some_and(|h| h > 0.0))
            .filter_map(|f| Some((*f, dist(f.position(host)?, at))))
            .filter(|(_, d)| *d <= GUARD)
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(f, _)| f);
        for r in near {
            if owner_of(host, r.id()) != Some(p.uuid) {
                continue;
            }
            seen.insert(r.id(), p.uuid);
            let tags = r.tags(host).unwrap_or_default();
            let born_day = tags.iter().any(|t| t == DAY_TAG);
            // Yoshika's stay their minute, day or night.
            if born_day != day && !tags.iter().any(|t| t == crate::yoshika::TURNED_TAG) {
                let _ = r.hurt(host, "minecraft:generic_kill", 1000.0, None, None);
                continue;
            }
            let Some(mob) = host.mob(r) else { continue };
            if TAMED.lock().is_ok_and(|t| !t.contains(&r.id())) {
                for g in mob.target_goals(host).unwrap_or_default() {
                    let _ = mob.remove_target_goal(host, g.id);
                }
                let _ = mob.set_persistence_required(host);
                if let (Some(l), Some(key)) = (host.living(r), host.effect_key("minecraft:fire_resistance")) {
                    l.add_effect(host, &mod_api::ActiveEffect::new(key, 24000, 0, false, true, true));
                }
                TAMED.lock().ok().map(|mut t| t.insert(r.id()));
            }
            let Some(there) = r.position(host) else { continue };
            let away = dist(there, at);
            if away > CALL_BACK {
                let _ = r.teleport_to(host, at, None);
                let _ = mob.set_target(host, None::<mod_api::LivingRef>);
                continue;
            }
            match foe.and_then(|f| host.living(f)) {
                Some(f) => {
                    let _ = mob.set_target(host, Some(f));
                    // A turned horse, camel or nautilus has no blow of its own: it runs its foe down.
                    if r.kind(host).is_some_and(|k| {
                            let kind = k.id(host);
                            kind == ZOGLIN || crate::yoshika::charges(&kind)
                        })
                        && let Some(foe) = foe
                        && let Some(to) = foe.position(host)
                    {
                        let _ = mob.move_to(host, to, 1.6);
                        if dist(there, to) <= 3.0 {
                            let bite = if tags.iter().any(|t| t == crate::yoshika::TURNED_TAG) { crate::yoshika::BITE as f32 } else { ZOGLIN_BITE };
                            crate::sdk::SpellHost::hurt_in(host, &p.dimension, foe.id(), bite, "minecraft:mob_attack", Some(r.id()));
                        }
                    }
                }
                None => {
                    let _ = mob.set_target(host, None::<mod_api::LivingRef>);
                    if away > FOLLOW {
                        let _ = mob.move_to(host, at, 1.2);
                    }
                }
            }
        }
    }
    TAMED.lock().ok().map(|mut t| t.retain(|id| seen.contains_key(id)));
    if let Ok(mut r) = RAISED.lock() {
        *r = seen;
    }
}

fn dist(a: [f64; 3], b: [f64; 3]) -> f64 {
    (0..3).map(|i| (a[i] - b[i]).powi(2)).sum::<f64>().sqrt()
}

/// Whether `mob` is raised and would go for one it must leave alone: a player, another of them, or a
/// doll. A zoglin picks its own foes.
pub fn leaves(mob: u32, target: u32, kind: &str) -> bool {
    RAISED.lock().is_ok_and(|r| r.contains_key(&mob) && (kind == "minecraft:player" || kind.starts_with("alice_dolls:") || r.contains_key(&target)))
}

/// Jiang shi never hurt players or each other, and their owner never hurts them. Read from what
/// the last second saw: the damage hook has no server host.
pub fn spared(victim: u32, causing: u32) -> bool {
    if causing == 0 || causing == victim {
        return false;
    }
    let Ok(raised) = RAISED.lock() else { return false };
    let victim_owner = raised.get(&victim).copied();
    if raised.contains_key(&causing) {
        return victim_owner.is_some() || PLAYER_IDS.lock().is_ok_and(|ids| ids.values().any(|v| *v == victim));
    }
    victim_owner.is_some_and(|o| PLAYER_IDS.lock().ok().and_then(|ids| ids.get(&o).copied()) == Some(causing))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn several_levels_are_paid_in_full() {
        assert_eq!(less(5, 0.5, 3.0), Some((2, 0.5)));
        assert_eq!(less(3, 0.0, 3.0), Some((0, 0.0)));
        assert_eq!(less(2, 0.9, 3.0), None);
    }

    #[test]
    fn a_spell_needs_five_pe_for_its_bonus() {
        let at = |n: i32| [format!("{PE_LEVEL_TAG}{n}")];
        assert!(!affords(&[]) && !affords(&at(0)) && !affords(&at(4)));
        assert!(affords(&at(5)) && affords(&at(999)));
    }

    #[test]
    fn an_awake_heart_makes_a_full_charge_half_as_strong_again() {
        assert_eq!(charged_by(1.0), 1.5);
        assert_eq!(charged_by(0.25), 1.125);
        assert_eq!(charged_by(9.0), 1.5);
    }

    #[test]
    fn day_turns_at_dusk() {
        assert!(is_day(0));
        assert!(is_day(12999));
        assert!(!is_day(13000));
        assert!(!is_day(23999));
        assert!(is_day(24000 + 6000));
    }

    #[test]
    fn only_zombie_kinds() {
        assert!(is_zombie("minecraft:husk") && is_zombie("minecraft:zombified_piglin") && is_zombie(ZOGLIN));
        assert!(!is_zombie("minecraft:skeleton"));
    }
}
