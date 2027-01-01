//! Nitori's Upgraded Kappa Wrench (Kappa Tech's item, which asks with tags on her): danmaku paid in
//! FE, from the wrench first and then from whatever else she carries. What a shot hits is ringed by
//! three cells, called for VEXP and a little FE, whose lasers run on the Kappa Cells in her inventory, then on the
//! wrench, then on her heart: every one drains alike, and the better cells hit harder. They go when
//! none has power left, or when called back. They keep to what was hit: with it gone they wait there a moment for the next, then leave.
//! Its other fire is [`crate::turret`]'s.

use std::collections::{HashMap, HashSet};
use std::sync::{LazyLock, Mutex};
use std::time::Duration;

use mod_api::{Hand, HostTransaction, ItemPlace, ItemResource, ServerHost, Text};

use crate::items::{color, cooled, sound};
use crate::props::Drawn;
use crate::sdk::{Caster, SpellHost};
use crate::seiga::has_tag;
use crate::shot::{form, shot_full};
use crate::vec::{V3, angle, v3};

const ITEM: &str = "kappa_tech:upgraded_kappa_wrench";
const FIRE_TAG: &str = "thkaguyamod.wrench_fire";
const ALLOY_TAG: &str = "thkaguyamod.wrench_alloy";
const RECALL_TAG: &str = "thkaguyamod.wrench_recall";
/// Gensokyo Flight's: an FE heart (Nitori's) pays a quarter less FE, and half that again in flight.
const FE_HEART_TAG: &str = "gensokyo_flight.special.fe";
const HEART_ON_TAG: &str = "gensokyo_flight.heart_on";
/// Kappa Tech's: the thousands of FE in a kappa's heart, while she holds the wrench; and, put on
/// her, the FE to take out of it.
const HEART_FE_TAG: &str = "kappa_tech.heart_fe.";
const HEART_COST_TAG: &str = "kappa_tech.heart_cost.";

const SHOT_FE: u32 = 5_000;
const SHOT_DAMAGE: f32 = 5.0;
const WAIT: Duration = Duration::from_millis(350);
/// VEXP the three cells cost, in tenths.
const CALL_TENTHS: u32 = 30;
/// And the FE, from where their lasers' comes.
const CALL_FE: u32 = 10_000;
const CELLS: usize = 3;
/// One laser: its FE, whatever the cell; ticks between a cell's lasers, the three taking turns.
const LASER_FE: u32 = 40_000;
const TURN: u32 = 11;
const ROUND: u32 = TURN * CELLS as u32;
const BEAM: u8 = 7;
/// How far from her they stay with a target, and how long they wait where the
/// last one was.
const LEASH: f64 = 48.0;
const IDLE: u32 = 20 * 8;
/// No new ones this soon after the last were sent off.
const AGAIN: u64 = 40;

/// The cells, worst first, and what their lasers do.
const TIERS: [(&str, f32); 5] = [
    ("kappa_tech:kappa_cell", 5.0),
    ("kappa_tech:upgraded_kappa_cell", 8.0),
    ("kappa_tech:giga_kappa_cell", 12.0),
    ("kappa_tech:creative_kappa_cell", 12.0),
    ("kappa_tech:infinite_kappa_cell", 12.0),
];

pub fn laser_damage(cell: &str) -> Option<f32> {
    TIERS.iter().find(|(id, _)| *id == cell).map(|(_, d)| *d)
}

struct Machines {
    entity: u32,
    dimension: String,
    at: [V3; CELLS],
    beam: [u8; CELLS],
    target: Option<u32>,
    /// The middle and width of what they last had for a target.
    about: (V3, f64),
    clock: u32,
    idle: u32,
}

#[derive(Default)]
struct State {
    now: u64,
    out: HashMap<u128, Machines>,
    gone: HashMap<u128, u64>,
    ours: HashSet<u32>,
    /// Who hit whom since the last tick.
    hits: Vec<(u32, u32)>,
}

static STATE: LazyLock<Mutex<State>> = LazyLock::new(Default::default);

/// What `cost` FE is to her.
pub fn price(cost: u32, fe_heart: bool, flying: bool) -> u32 {
    let share = if !fe_heart { 0.0 } else if flying { 0.375 } else { 0.25 };
    (cost as f32 * (1.0 - share)).ceil() as u32
}

/// Takes `cost` FE out of the item at `place`: all of it or none.
fn take(host: &mut dyn ServerHost, place: &ItemPlace, cost: u32) -> bool {
    let Some(stack) = place.stack(host) else { return false };
    if stack.count() != 1 {
        return false;
    }
    host.transaction(|host, tx| {
        let scratch = host.scratch_stack(tx, stack.clone()).ok().flatten().ok_or(())?;
        let energy = scratch.capability(host, &mod_api::ITEM_ENERGY).ok_or(())?;
        let mut left = cost;
        // An item gives only so much at a time.
        while left > 0 {
            let came = energy.extract(host, tx, left);
            if came == 0 {
                return Err(());
            }
            left = left.saturating_sub(came);
        }
        drop(energy);
        let spent = host.scratch_take(tx, &scratch).ok_or(())?;
        if place.extract(host, tx, &ItemResource::of(&stack), 1) != 1 || place.insert(host, tx, &ItemResource::of(&spent), 1) != 1 {
            return Err(());
        }
        Ok::<_, ()>(())
    })
    .is_ok()
}

const SLOTS: std::ops::Range<i32> = 0..36;

/// The slots of the cells she carries, the best first, with their lasers' damage.
fn cells(host: &mut dyn ServerHost, player: u128) -> Vec<(i32, f32)> {
    let mut all: Vec<(i32, f32)> = SLOTS
        .filter_map(|slot| {
            let id = (ItemPlace::PlayerSlot { player, slot }).stack(host)?.item().id(host);
            Some((slot, laser_damage(&id)?))
        })
        .collect();
    all.sort_by(|a, b| b.1.total_cmp(&a.1));
    all
}

pub fn cost_of(host: &mut dyn ServerHost, p: &Caster, cost: u32) -> u32 {
    let me = p.entity_id as u32;
    price(cost, has_tag(host, me, FE_HEART_TAG), has_tag(host, me, HEART_ON_TAG))
}

fn say(host: &mut dyn ServerHost, p: &Caster, text: &str) {
    if cooled(p.uuid, "wrench_says", Duration::from_secs(2)) {
        host.action_bar(p.uuid, Text::literal(text));
    }
}

/// Where a shot's FE may come from, in turn: her hands, then the rest of what she carries.
fn purses(player: u128) -> impl Iterator<Item = ItemPlace> {
    [Hand::Main, Hand::Off]
        .into_iter()
        .map(move |hand| ItemPlace::PlayerHand { player, hand })
        .chain(SLOTS.map(move |slot| ItemPlace::PlayerSlot { player, slot }))
}

/// Takes a shot's FE: from the wrench, or else from anything she carries.
pub fn pay_shot(host: &mut dyn ServerHost, p: &Caster) -> bool {
    if p.game_mode == 1 || p.free {
        return true;
    }
    let cost = cost_of(host, p, SHOT_FE);
    let paid = purses(p.uuid).any(|place| take(host, &place, cost));
    if !paid {
        say(host, p, "Out of FE: charge the wrench, or carry a charged Kappa Cell");
    }
    paid
}

/// Whether `thousands` of FE, as a heart's tag says it holds, cover `cost`.
fn covers(thousands: &str, cost: u32) -> bool {
    thousands.parse::<u64>().is_ok_and(|k| k * 1000 >= u64::from(cost))
}

/// The wrenches she carries, those in her hands first: put away, one still powers her cells.
fn wrenches(host: &mut dyn ServerHost, player: u128) -> Vec<ItemPlace> {
    purses(player).filter(|place| place.stack(host).is_some_and(|s| s.item().id(host) == ITEM)).collect()
}

/// Whether her heart has `cost` FE to take.
fn heart_holds(host: &mut dyn ServerHost, p: &Caster, cost: u32) -> bool {
    let Some(e) = host.entity(p.entity_id as u32) else { return false };
    let tags = e.tags(host).unwrap_or_default();
    // What was asked of it a moment ago is not off its count yet.
    !tags.iter().any(|t| t.starts_with(HEART_COST_TAG)) && tags.iter().any(|t| t.strip_prefix(HEART_FE_TAG).is_some_and(|k| covers(k, cost)))
}

fn pay_heart(host: &mut dyn ServerHost, p: &Caster, cost: u32) -> bool {
    heart_holds(host, p, cost) && host.entity(p.entity_id as u32).is_some_and(|e| e.add_tag(host, &format!("{HEART_COST_TAG}{cost}")))
}

/// Takes `cost` FE from her wrench, or else from her heart: all of it from one, or nothing.
pub fn pay_wrench_or_heart(host: &mut dyn ServerHost, p: &Caster, cost: u32) -> bool {
    wrenches(host, p.uuid).iter().any(|place| take(host, place, cost)) || pay_heart(host, p, cost)
}

fn fire(host: &mut dyn ServerHost, p: &Caster) {
    if !cooled(p.uuid, "kappa_wrench", WAIT) || !pay_shot(host, p) {
        return;
    }
    let me = p.entity_id as u32;
    let from = V3::from_array(p.position) + v3(0.0, f64::from(p.eye_height), 0.0) + angle(p.yaw, p.pitch) * 0.8;
    let ids = crate::fire_now(&p.dimension, me, |f| {
        for i in -1..=1 {
            let d = shot_full(form::CRYSTAL, if i == 0 { color::YELLOW } else { color::ORANGE }, 0.35, SHOT_DAMAGE, 0, 50, 0);
            f.shot(from, angle(p.yaw + i as f32 * 4.0, p.pitch), 0.0, 1.8, 2.2, 0.0, V3::ZERO, d);
        }
    });
    if let Ok(mut s) = STATE.lock() {
        if s.ours.len() > 4096 {
            s.ours.clear();
        }
        s.ours.extend(ids);
    }
    sound(host, p, "minecraft:block.beacon.power_select", 1.8);
}

/// A shot landed: hers sends the cells after what it hit.
pub fn hit(shot: u32, owner: u32, victim: u32, kind: &str) {
    if let Ok(mut s) = STATE.lock()
        && s.ours.remove(&shot)
        && !kind.starts_with("alice_dolls:")
    {
        s.hits.push((owner, victim));
    }
}

/// The middle and width of `id`, if it is there.
fn about(host: &mut dyn ServerHost, dimension: &str, id: u32) -> Option<(V3, f64)> {
    let b = crate::bodies(host, dimension).into_iter().find(|(i, _, _)| *i == id)?.2;
    Some((crate::middle(b), (b[1][0] - b[0][0]).max(b[1][2] - b[0][2])))
}

/// Calls the three cells to `victim`, or sends on those already out: they are about it at once.
fn call(host: &mut dyn ServerHost, p: &Caster, victim: u32) {
    let Some((mid, wide)) = about(host, &p.dimension, victim) else { return };
    {
        let Ok(mut s) = STATE.lock() else { return };
        if let Some(m) = s.out.get_mut(&p.uuid) {
            if m.target != Some(victim) {
                m.at = std::array::from_fn(|i| ring(mid, wide, m.clock, i));
                m.beam = [0; CELLS];
            }
            m.target = Some(victim);
            m.about = (mid, wide);
            m.idle = 0;
            return;
        }
        if !p.rested && s.gone.get(&p.uuid).is_some_and(|t| s.now < t + AGAIN) {
            return;
        }
    }
    if p.game_mode != 1 && !p.free {
        let fe = cost_of(host, p, CALL_FE);
        // Enough for a laser after it. Found before the VEXP goes, and taken after: a call that
        // fails costs nothing.
        let needs = fe + cost_of(host, p, LASER_FE);
        let mut items: Vec<ItemPlace> = cells(host, p.uuid).into_iter().map(|(slot, _)| ItemPlace::PlayerSlot { player: p.uuid, slot }).collect();
        items.extend(wrenches(host, p.uuid));
        let purse = items.into_iter().find(|place| holds(host, place, needs));
        if purse.is_none() && !heart_holds(host, p, needs) {
            say(host, p, "The summoned cells need FE in a Kappa Cell, the wrench or your heart");
            return;
        }
        if !crate::vexp::take_tenths(host, p.uuid, CALL_TENTHS) {
            say(host, p, "Summoning the cells takes 3 VEXP");
            return;
        }
        match purse {
            Some(place) => take(host, &place, fe),
            None => pay_heart(host, p, fe),
        };
    }
    if let Ok(mut s) = STATE.lock() {
        s.out.insert(p.uuid, Machines {
            entity: p.entity_id as u32,
            dimension: p.dimension.clone(),
            at: std::array::from_fn(|i| ring(mid, wide, 0, i)),
            beam: [0; CELLS],
            target: Some(victim),
            about: (mid, wide),
            clock: 0,
            idle: 0,
        });
    }
    sound(host, p, "minecraft:block.beacon.activate", 1.4);
}

/// Whether the item at `place` could pay `cost` FE.
fn holds(host: &mut dyn ServerHost, place: &ItemPlace, cost: u32) -> bool {
    let Some(stack) = place.stack(host) else { return false };
    let mut amount = 0;
    let _ = host.transaction(|host, tx| {
        let scratch = host.scratch_stack(tx, stack.clone()).ok().flatten().ok_or(())?;
        amount = scratch.capability(host, &mod_api::ITEM_ENERGY).ok_or(())?.amount(host);
        // Nothing is kept of it.
        Err::<(), ()>(())
    });
    stack.count() == 1 && amount >= cost
}

/// One laser of the `i`th cell: from her `i`th best cell, or the next with power, or else from the
/// wrench or her heart, as a plain cell's. Its damage.
fn power(host: &mut dyn ServerHost, p: &Caster, i: usize) -> Option<f32> {
    let cells = cells(host, p.uuid);
    if p.free || p.game_mode == 1 {
        return Some(cells.get(i % cells.len().max(1)).map_or(TIERS[0].1, |c| c.1));
    }
    let cost = cost_of(host, p, LASER_FE);
    (0..cells.len()).map(|k| cells[(i + k) % cells.len()]).find_map(|(slot, damage)| {
        take(host, &ItemPlace::PlayerSlot { player: p.uuid, slot }, cost).then_some(damage)
    })
    .or_else(|| pay_wrench_or_heart(host, p, cost).then_some(TIERS[0].1))
}

/// Where the `i`th cell floats, about something `wide` with its middle at `middle`.
pub fn ring(middle: V3, wide: f64, clock: u32, i: usize) -> V3 {
    let a = f64::from(clock) * 0.05 + i as f64 * std::f64::consts::TAU / CELLS as f64;
    let r = wide * 0.5 + 2.0;
    middle + v3(a.cos() * r, 0.7 + (f64::from(clock) * 0.08 + i as f64).sin() * 0.25, a.sin() * r)
}

fn go(from: V3, to: V3) -> V3 {
    let way = to - from;
    let d = way.length();
    if d <= 1.4 || d > 64.0 { to } else { from + way * ((1.4f64).max(d * 0.15) / d) }
}

/// Each server tick.
pub fn tick(host: &mut dyn ServerHost, drawn: &mut Vec<(String, Drawn)>) {
    let casters = host.casters();
    let hits = {
        let Ok(mut s) = STATE.lock() else { return };
        s.now += 1;
        let now = s.now;
        s.gone.retain(|_, t| now < *t + AGAIN);
        std::mem::take(&mut s.hits)
    };
    for p in &casters {
        let asked = has_tag(host, p.entity_id as u32, FIRE_TAG);
        let there = [Hand::Main, Hand::Off]
            .into_iter()
            .any(|hand| (ItemPlace::PlayerHand { player: p.uuid, hand }).stack(host).is_some_and(|s| s.item().id(host) == ITEM));
        let fires = there && asked;
        let throws = there && has_tag(host, p.entity_id as u32, ALLOY_TAG);
        for tag in [FIRE_TAG, ALLOY_TAG, RECALL_TAG] {
            if !has_tag(host, p.entity_id as u32, tag) {
                continue;
            }
            if let Some(e) = host.entity(p.entity_id as u32) {
                let _ = e.remove_tag(host, tag);
            }
            if tag != RECALL_TAG {
                continue;
            }
            if STATE.lock().is_ok_and(|mut s| {
                let now = s.now;
                s.out.remove(&p.uuid).is_some() && s.gone.insert(p.uuid, now).is_none()
            }) {
                sound(host, p, "minecraft:block.beacon.deactivate", 1.4);
            }
        }
        if fires {
            fire(host, p);
        }
        if throws {
            crate::turret::throw(host, p);
        }
    }
    for (owner, victim) in hits {
        if let Some(p) = casters.iter().find(|p| p.entity_id as u32 == owner) {
            call(host, p, victim);
        }
    }
    let out = STATE.lock().map(|mut s| std::mem::take(&mut s.out)).unwrap_or_default();
    for (uuid, mut m) in out {
        // Gone, dead, reborn or in another world: so are they.
        let Some(p) = casters.iter().find(|p| p.uuid == uuid && p.entity_id as u32 == m.entity && p.dimension == m.dimension && p.health > 0.0) else {
            continue;
        };
        m.clock = m.clock.wrapping_add(1);
        let me = V3::from_array(p.position) + v3(0.0, f64::from(p.eye_height) * 0.6, 0.0);
        let foe = m.target.and_then(|t| {
            let e = host.entity(t)?;
            let alive = host.living(e).and_then(|l| l.health(host)).is_some_and(|h| h > 0.0);
            let (mid, wide) = about(host, &m.dimension, t)?;
            (alive && (mid - me).length() <= LEASH).then_some((t, mid, wide))
        });
        if foe.is_none() {
            m.target = None;
            m.idle += 1;
            if m.idle > IDLE {
                left(host, p, "Your cells went back");
                continue;
            }
        }
        if let Some((_, mid, wide)) = foe {
            m.about = (mid, wide);
        }
        let (mid, wide) = m.about;
        for i in 0..CELLS {
            m.at[i] = go(m.at[i], ring(mid, wide, m.clock, i));
            m.beam[i] = if foe.is_some() { m.beam[i].saturating_sub(1) } else { 0 };
        }
        let turn = m.clock % ROUND;
        let mut spent = false;
        if let Some((t, mid, wide)) = foe
            && turn % TURN == 0
            && let i = (turn / TURN) as usize
            && (m.at[i] - mid).length() < wide * 0.5 + 6.0
        {
            match power(host, p, i) {
                Some(damage) => {
                    m.beam[i] = BEAM;
                    crate::beam_hurt(host, &m.dimension, t, damage, m.entity);
                    if let Some(l) = host.level(&m.dimension) {
                        l.play_sound(host, "minecraft:entity.guardian.attack", m.at[i].array(), mod_api::SoundSource::Players, 0.4, 1.9);
                    }
                }
                None => spent = true,
            }
        }
        if spent {
            left(host, p, "Your Kappa Cells, wrench and heart are out of FE");
            continue;
        }
        for i in 0..CELLS {
            let to = if m.beam[i] > 0 { mid - m.at[i] } else { V3::ZERO };
            drawn.push((m.dimension.clone(), Drawn::Cell { owner: m.entity.wrapping_mul(4).wrapping_add(i as u32), at: m.at[i], beam: to }));
        }
        if let Ok(mut s) = STATE.lock() {
            s.out.insert(uuid, m);
        }
    }
}

/// They went by themselves.
fn left(host: &mut dyn ServerHost, p: &Caster, why: &str) {
    host.action_bar(p.uuid, Text::literal(why));
    sound(host, p, "minecraft:block.beacon.deactivate", 1.4);
    if let Ok(mut s) = STATE.lock() {
        let now = s.now;
        s.gone.insert(p.uuid, now);
    }
}

pub fn forget() {
    if let Ok(mut s) = STATE.lock() {
        *s = State::default();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn better_cells_hit_harder() {
        let d = |c: &str| laser_damage(&format!("kappa_tech:{c}"));
        assert!(d("kappa_cell") < d("upgraded_kappa_cell") && d("upgraded_kappa_cell") < d("giga_kappa_cell"));
        assert_eq!(d("kappa_server"), None);
    }

    #[test]
    fn her_heart_makes_it_cheaper() {
        assert_eq!(price(40_000, false, true), 40_000);
        assert_eq!(price(40_000, true, false), 30_000);
        assert_eq!(price(40_000, true, true), 25_000);
    }

    #[test]
    fn calling_them_is_a_little() {
        assert!(SHOT_FE < CALL_FE && CALL_FE < LASER_FE);
        assert_eq!(price(CALL_FE, true, false), 7_500);
        // The wrench in hand pays before the cells do.
        assert!(matches!(purses(7).next(), Some(ItemPlace::PlayerHand { hand: Hand::Main, .. })));
        assert_eq!(purses(7).count(), 38);
    }

    #[test]
    fn they_stand_apart_round_it() {
        let m = v3(5.0, 70.0, 5.0);
        let at: Vec<V3> = (0..CELLS).map(|i| ring(m, 0.6, 77, i)).collect();
        for i in 0..CELLS {
            assert!((at[i] - at[(i + 1) % CELLS]).length() > 3.0);
            assert!((at[i] - m).length() < 3.5);
        }
    }

    #[test]
    fn a_heart_pays_what_it_holds() {
        assert!(covers("50", 50_000) && !covers("49", 50_000) && !covers("", 1));
    }

    #[test]
    fn they_get_there() {
        let (mut at, to) = (V3::ZERO, v3(30.0, 5.0, 0.0));
        for _ in 0..40 {
            at = go(at, to);
        }
        assert_eq!(at, to);
    }
}
