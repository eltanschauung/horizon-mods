//! Yuyuko's fan and her cherry tree.
//!
//! The fan throws ghostly butterflies. Used while sneaking it takes a lot of experience (VEXP first,
//! at double) and holds it as petals; each throw spends one for more and stronger butterflies, and
//! by her tree they are far stronger still. Petals not thrown fade, some every half minute.
//!
//! The tree (Lunatic's Magic page asks for it with [`TREE_TAG`]) stands a while where she calls it.
//! While she is near it, all her danmaku hits harder. It is only drawn (`props`): no block is placed.

use std::collections::{HashMap, HashSet};
use std::sync::{LazyLock, Mutex};
use std::time::Duration;

use mod_api::{ClipBlock, ClipFluid, Compound, Hand, HostTransaction, ItemPlace, ItemStack, ParticleKey, ParticleOptions, ServerHost, Tag, Text};

use crate::items::{color, cooled, sound};
use crate::props::Drawn;
use crate::sdk::{Caster, SpellHost};
use crate::seiga::{charge_boost, has_tag, hunger, pay_levels};
use crate::shot::{form, shot_full};
use crate::vec::{V3, angle, v3};

pub const FAN: &str = "lunatic:yuyuko_fan";
pub const TREE_TAG: &str = "thkaguyamod.yuyuko_tree";
const PETALS: &str = "yuyuko_petals";
/// What a charge costs in levels, what it gives, and the most the fan holds.
const CHARGE_LEVELS: i32 = 5;
const CHARGE: i32 = 10;
pub const HOLDS: i32 = 50;
/// Petals a carried fan loses, and how often.
const FADES: i32 = 10;
const FADE_EVERY: u64 = 30 * 20;
/// Experience a throw costs, in levels.
const LEVELS: f32 = 0.05;

const STANDS: u64 = 60 * 20;
const RECHARGE: u64 = 120 * 20;
const REACH: f64 = 16.0;
/// What all her danmaku is multiplied by near it.
const BLOOM: f32 = 1.5;
/// Two fifths of a level of experience, or four times that of VEXP first.
const TREE_TENTHS: u32 = 16;
const TREE_LEVELS: f32 = 0.4;
const TREE_HUNGER: i32 = 16;

struct Tree {
    entity: u32,
    dimension: String,
    at: V3,
    until: u64,
}

#[derive(Default)]
struct State {
    now: u64,
    trees: HashMap<u128, Tree>,
    ready: HashMap<u128, u64>,
    /// When the petals each carries fade next.
    fade: HashMap<u128, u64>,
}

static STATE: LazyLock<Mutex<State>> = LazyLock::new(Default::default);
/// Entity ids of who is near their own tree.
static NEAR: LazyLock<Mutex<HashSet<u32>>> = LazyLock::new(Default::default);
static PETAL: LazyLock<Mutex<Option<ParticleKey>>> = LazyLock::new(Default::default);

pub fn register(r: &mut dyn mod_api::Registrar) {
    if let Ok(mut p) = PETAL.lock() {
        *p = Some(r.particle_key("minecraft:cherry_leaves"));
    }
}

/// What the danmaku of `owner` is multiplied by.
pub fn bloom(owner: u32) -> f32 {
    if NEAR.lock().is_ok_and(|n| n.contains(&owner)) { BLOOM } else { 1.0 }
}

fn custom(c: &Compound) -> Option<&Compound> {
    match c.get(&"minecraft:custom_data".into()) {
        Some(Tag::Compound(d)) => Some(d),
        _ => None,
    }
}

pub fn petals(stack: &ItemStack) -> i32 {
    stack.components().and_then(|c| match custom(c.as_nbt())?.get(&PETALS.into()) {
        Some(Tag::Int(n)) => Some((*n).clamp(0, HOLDS)),
        _ => None,
    }).unwrap_or(0)
}

fn set_petals(host: &mut dyn ServerHost, place: ItemPlace, was: &ItemStack, n: i32) -> bool {
    host.transaction(|host, tx| {
        if place.stack(host).as_ref() != Some(was) {
            return Err(());
        }
        place
            .edit(host, tx, |s| {
                let mut patch = s.components().map(|c| c.as_nbt().clone()).unwrap_or_default();
                let mut data = custom(&patch).cloned().unwrap_or_default();
                data.insert(PETALS.into(), Tag::Int(n));
                patch.insert("minecraft:custom_data".into(), Tag::Compound(data));
                let _ = s.set_components(patch);
            })
            .then_some(())
            .ok_or(())
    })
    .is_ok()
}

/// A throw: butterflies in a row, rows, and damage each (before the tree's own share).
pub fn shape(charged: bool, tree: bool) -> (i32, i32, f32) {
    match (charged, tree) {
        (false, _) => (7, 1, 4.0),
        (true, false) => (9, 2, 6.0),
        (true, true) => (11, 3, 10.0),
    }
}

/// Five levels at once, VEXP first.
fn pay_charge(host: &mut dyn ServerHost, p: &Caster) -> bool {
    if p.free || p.game_mode == 1 || crate::vexp::take_tenths(host, p.uuid, CHARGE_LEVELS as u32 * 20) {
        return true;
    }
    p.xp_level >= CHARGE_LEVELS && host.player(p.uuid).is_some_and(|x| x.set_experience_levels(host, p.xp_level - CHARGE_LEVELS))
}

pub fn fan(host: &mut dyn ServerHost, p: &Caster, from: V3, look: V3, me: u32) {
    let found = [Hand::Main, Hand::Off].into_iter().find_map(|hand| {
        let place = ItemPlace::PlayerHand { player: p.uuid, hand };
        let stack = place.stack(host)?;
        (crate::moved::id(host, &stack) == FAN).then_some((place, stack))
    });
    let Some((place, stack)) = found else { return };
    let have = petals(&stack);
    if p.sneaking {
        if !cooled(p.uuid, "yuyuko_charge", Duration::from_millis(400)) {
            return;
        }
        if have >= HOLDS {
            host.action_bar(p.uuid, Text::literal(format!("The fan is full: {HOLDS} petals")));
        } else if !pay_charge(host, p) {
            host.action_bar(p.uuid, Text::literal(format!("A charge takes {} VEXP or {CHARGE_LEVELS} levels", CHARGE_LEVELS * 2)));
        } else {
            let n = (have + CHARGE).min(HOLDS);
            if set_petals(host, place, &stack, n) {
                host.action_bar(p.uuid, Text::literal(format!("Petals: {n} of {HOLDS}")));
                sound(host, p, "minecraft:block.amethyst_block.chime", 0.8);
            }
        }
        return;
    }
    if !cooled(p.uuid, "yuyuko", Duration::from_millis(1000)) {
        return;
    }
    if p.game_mode != 1 && !crate::gun::pay(host, p, LEVELS) {
        if cooled(p.uuid, "yuyuko_xp", Duration::from_secs(2)) {
            host.action_bar(p.uuid, Text::literal("Needs experience or VEXP"));
        }
        return;
    }
    let charged = have > 0 && (p.free || p.game_mode == 1 || set_petals(host, place, &stack, have - 1));
    let (n, rows, damage) = shape(charged, bloom(me) > 1.0);
    let damage = damage * charge_boost(host, me, if charged { 1.0 } else { 0.0 });
    crate::fire_now(&p.dimension, me, |f| {
        for row in 0..rows {
            let up = 12.0 * (row as f32 - (rows - 1) as f32 / 2.0);
            let way = if rows == 1 { look } else { angle(p.yaw, (p.pitch + up).clamp(-90.0, 90.0)) };
            let tint = if row % 2 == 0 { color::PURPLE } else { color::RED };
            let d = shot_full(form::BUTTERFLY, tint, if charged { 0.6 } else { 0.45 }, damage, 0, 60, 0);
            f.wide(from, way, 0.0, 9999, 0.5, 0.9, 0.02, V3::ZERO, d, n, 70.0, 0.3, 0.0);
        }
    });
    if charged {
        host.action_bar(p.uuid, Text::literal(format!("Petals: {}", have - i32::from(p.game_mode != 1 && !p.free))));
    }
    sound(host, p, "minecraft:entity.allay.item_thrown", 0.7);
}

fn call_tree(host: &mut dyn ServerHost, p: &Caster, now: u64) {
    let left = STATE.lock().ok().and_then(|s| s.ready.get(&p.uuid).filter(|r| !p.rested && now < **r).map(|r| r - now));
    if let Some(left) = left {
        host.action_bar(p.uuid, Text::literal(format!("Recharging: {}s", left.div_ceil(20))));
        return;
    }
    // Before her, on the ground if there is any near.
    let ahead = V3::from_array(p.position) + angle(p.yaw, 0.0) * 4.0;
    let top = ahead + v3(0.0, 2.0, 0.0);
    let ground = host.level(&p.dimension).and_then(|l| {
        l.clip(host, top.array(), (ahead - v3(0.0, 8.0, 0.0)).array(), ClipBlock::Collider, ClipFluid::None)
            .filter(|h| !h.miss && !h.world_border && !h.inside)
    });
    let y = ground.map_or(p.position[1], |h| h.location[1]);
    let at = v3(ahead.x.floor(), (y + 0.001).floor(), ahead.z.floor());
    if !pay_levels(host, p, TREE_TENTHS, TREE_LEVELS) {
        host.action_bar(p.uuid, Text::literal("Needs experience or VEXP"));
        return;
    }
    if p.game_mode != 1 {
        hunger(host, p, TREE_HUNGER);
    }
    if let Ok(mut s) = STATE.lock() {
        s.ready.retain(|_, r| now < *r);
        s.ready.insert(p.uuid, now + RECHARGE);
        s.trees.insert(p.uuid, Tree { entity: p.entity_id as u32, dimension: p.dimension.clone(), at, until: now + STANDS });
    }
    sound(host, p, "minecraft:block.cherry_leaves.place", 0.6);
    host.action_bar(p.uuid, Text::literal(format!("The cherry tree blooms for {}s", STANDS / 20)));
}

/// Whether someone at `pos` is near the tree at `at`.
fn near(at: V3, pos: V3) -> bool {
    let foot = at + v3(0.5, 0.0, 0.5);
    (pos.x - foot.x).hypot(pos.z - foot.z) <= REACH && (pos.y - foot.y).abs() <= REACH
}

/// What is left of `n` petals once some fade.
fn faded(n: i32) -> i32 {
    (n - FADES).max(0)
}

/// Petals carried fade: the first time half a minute after there are any.
fn fade(host: &mut dyn ServerHost, p: &Caster, now: u64) {
    let fans: Vec<(ItemPlace, ItemStack, i32)> = (0..36)
        .chain([-106])
        .filter_map(|slot| {
            let place = ItemPlace::PlayerSlot { player: p.uuid, slot };
            let stack = place.stack(host)?;
            let n = petals(&stack);
            (n > 0).then_some((place, stack, n))
        })
        .collect();
    {
        let Ok(mut s) = STATE.lock() else { return };
        if fans.is_empty() {
            s.fade.remove(&p.uuid);
            return;
        }
        let next = s.fade.entry(p.uuid).or_insert(now + FADE_EVERY);
        if now < *next {
            return;
        }
        *next = now + FADE_EVERY;
    }
    for (place, stack, n) in fans {
        let left = faded(n);
        if set_petals(host, place, &stack, left) {
            host.action_bar(p.uuid, Text::literal(format!("{} petals faded: {left} left", n - left)));
        }
    }
}

/// Each server tick.
pub fn tick(host: &mut dyn ServerHost, drawn: &mut Vec<(String, Drawn)>) {
    let now = {
        let Ok(mut s) = STATE.lock() else { return };
        s.now += 1;
        s.now
    };
    let casters = host.casters();
    for p in &casters {
        let me = p.entity_id as u32;
        if has_tag(host, me, TREE_TAG) {
            if let Some(e) = host.entity(me) {
                let _ = e.remove_tag(host, TREE_TAG);
            }
            call_tree(host, p, now);
        }
    }
    if now % 20 == 0 {
        if let Ok(mut s) = STATE.lock() {
            s.fade.retain(|id, _| casters.iter().any(|p| p.uuid == *id));
        }
        for p in &casters {
            fade(host, p, now);
        }
    }
    let mut by = HashSet::new();
    let mut shed = Vec::new();
    {
        let Ok(mut s) = STATE.lock() else { return };
        s.trees.retain(|id, t| {
            let Some(p) = casters.iter().find(|p| p.uuid == *id && p.entity_id as u32 == t.entity) else { return false };
            if now >= t.until || p.health <= 0.0 {
                return false;
            }
            if p.dimension == t.dimension && near(t.at, V3::from_array(p.position)) {
                by.insert(t.entity);
            }
            drawn.push((t.dimension.clone(), Drawn::Tree { owner: t.entity, at: t.at }));
            if now % 8 == 0 {
                shed.push((t.dimension.clone(), t.at));
            }
            true
        });
    }
    if let Ok(mut n) = NEAR.lock() {
        *n = by;
    }
    let petal = PETAL.lock().ok().and_then(|p| *p);
    for (dimension, at) in shed {
        if let (Some(level), Some(key)) = (host.level(&dimension), petal) {
            let from = (at + v3(0.5, 6.0, 0.5)).array();
            level.send_particles(host, &ParticleOptions::simple(key), None, from, [3.0, 1.0, 3.0], 0.0, 4);
        }
    }
}

pub fn forget() {
    if let Ok(mut s) = STATE.lock() {
        *s = State::default();
    }
    if let Ok(mut n) = NEAR.lock() {
        n.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_charged_fan_is_stronger_and_far_stronger_by_the_tree() {
        let all = |(n, rows, d): (i32, i32, f32)| (n * rows) as f32 * d;
        assert!(all(shape(true, false)) > 2.0 * all(shape(false, false)));
        assert!(all(shape(true, true)) > 2.0 * all(shape(true, false)));
        assert_eq!(shape(false, true), shape(false, false));
    }

    #[test]
    fn a_full_fan_is_empty_in_two_and_a_half_minutes() {
        let mut n = HOLDS;
        for left in [40, 30, 20, 10, 0, 0] {
            n = faded(n);
            assert_eq!(n, left);
        }
        assert_eq!(faded(7), 0);
    }

    #[test]
    fn only_near_the_tree() {
        let at = v3(10.0, 64.0, 10.0);
        assert!(near(at, v3(10.0, 64.0, 26.0)));
        assert!(!near(at, v3(10.0, 64.0, 28.0)));
        assert!(!near(at, v3(10.0, 90.0, 10.0)));
    }

    #[test]
    fn only_hers_bloom() {
        NEAR.lock().unwrap().insert(99_001);
        assert_eq!(bloom(99_001), BLOOM);
        assert_eq!(bloom(99_002), 1.0);
    }
}
