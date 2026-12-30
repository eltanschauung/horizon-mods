//! Junko's purification (Lunatic's Magic page asks for each spell with its tag):
//! - Steal Danmaku: for 15 seconds, danmaku that goes past her within a few blocks without hitting
//!   her is hers. Touhou Mobs keeps its own shots, so it reads [`STEALING`] on her, takes those that
//!   pass her the same way, and says how many with [`STOLEN`].
//! - Purify Danmaku: what she holds gathers for a moment and goes out where she looks, in a shape
//!   that depends on how many she had; the longer it gathers, the more there are.
//!
//! She also charges danmaku further than anyone, and alone can charge a spell card: held, then let
//! go, up to [`CARD_BONUS`] stronger. An awake heart makes all of it better.

use std::collections::HashMap;
use std::sync::{LazyLock, Mutex};

use mod_api::{Hand, HostTransaction as _, ItemPlace, ServerHost, Text};

use crate::items::{color, sound};
use crate::pattern::Fire;
use crate::rt::{cross, jnorm};
use crate::sdk::{Caster, SpellHost};
use crate::seiga::{hunger, pay_levels, spell_boost};
use crate::shot::{Shot, form, laser, shot_full};
use crate::vec::{V3, angle, v3};

pub const STEAL_TAG: &str = "thkaguyamod.junko_steal";
pub const PURIFY_TAG: &str = "thkaguyamod.junko_fire";
/// On her while she steals, with her reach in tenths of a block after it.
const STEALING: &str = "thkaguyamod.stealing.";
/// Shots another mod took for her, to add to hers.
const STOLEN: &str = "thkaguyamod.stolen.";
const JUNKO_TAG: &str = "gensokyo_flight.perk.junko";
const AWAKE_TAG: &str = "gensokyo_flight.heart_awake";

const STEAL_TICKS: u64 = 15 * 20;
const STEAL_REST: u64 = 60 * 20;
/// Two food points, saturation first.
const STEAL_HUNGER: i32 = 16;
/// Two fifths of a level of experience, or twice that of VEXP first.
const PURIFY_TENTHS: u32 = 8;
const PURIFY_LEVELS: f32 = 0.4;
const PURIFY_HUNGER: i32 = 8;
const DAMAGE: f32 = 10.0;
/// With this many held, her other danmaku is as strong as they make it.
const FULL: u32 = 200;
/// At most this many shots go out: what is over makes each hit harder.
const SHOTS_MOST: u32 = 120;
/// So many of Arcadian Dream's bullets are worth one shot: it fires them by the hundred.
const ARCADIAN: u32 = 3;
/// What a full store adds to all her danmaku while she holds it.
const HELD_BONUS: f32 = 0.5;
/// A hit while she steals costs her this share of what she holds, this many at least; the hits of
/// half a second count as one.
const LOSS: u32 = 4;
const LOSS_LEAST: u32 = 5;
const LOSS_REST: u64 = 10;
/// Her own spell card (`cards::Card::MurderousLilies`): its uses, and the experience points each is
/// worth. What she picks up goes into it first, as Mending's does.
pub const CARD: &str = "lunatic:junko_spell_card";
pub const CARD_USES: u32 = 8;
pub const CARD_POINTS: u32 = 20;
/// Three food points, and three levels of experience, or twice that of VEXP first.
pub const CARD_HUNGER: i32 = 24;
pub const CARD_TENTHS: u32 = 60;
pub const CARD_LEVELS: f32 = 3.0;
/// With no uses left, an awake heart gives one back for this much PE as she casts it.
pub const CARD_PE: i32 = 20;
/// How much harder her danmaku strikes, fully charged.
pub const CHARGE_BONUS: f32 = 0.15;
/// And her spell cards.
pub const CARD_BONUS: f32 = 0.10;
const CARD_TICKS: u32 = 40;
/// A held use key clicks again every few ticks: a longer gap is a let-go.
const LET_GO: u64 = 6;

/// What an awake heart betters.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Power {
    radius: f64,
    gather: u32,
    more: f32,
}

fn power(awake: bool) -> Power {
    if awake {
        Power { radius: 4.0, gather: 40, more: 1.0 }
    } else {
        Power { radius: 3.0, gather: 60, more: 0.5 }
    }
}

#[derive(Clone, Default)]
struct Her {
    me: u32,
    dimension: String,
    was: V3,
    now: V3,
    radius: f64,
    until: u64,
    ready: u64,
    stored: u32,
    /// Arcadian bullets taken that don't make a whole one yet.
    crumbs: u32,
    struck: u64,
    told: u32,
    gathering: Option<u32>,
    sneaking: bool,
}

struct Held {
    hand: Hand,
    item: String,
    ticks: u32,
    click: u64,
}

static NOW: Mutex<u64> = Mutex::new(0);
static HERS: LazyLock<Mutex<HashMap<u128, Her>>> = LazyLock::new(Default::default);
static CARDS: LazyLock<Mutex<HashMap<u128, Held>>> = LazyLock::new(Default::default);

fn now() -> u64 {
    NOW.lock().map_or(0, |n| *n)
}

fn dot(a: V3, b: V3) -> f64 {
    a.x * b.x + a.y * b.y + a.z * b.z
}

/// Whether what went from `prev` to `pos` came nearest a body that went from `was` to `now` in this
/// very move, and within `radius` of it: it went past, whichever of them moved.
pub fn passes(was: V3, now: V3, prev: V3, pos: V3, radius: f64) -> bool {
    let (a, b) = (prev - was, pos - now);
    let d = b - a;
    let long = dot(d, d);
    if long < 1e-9 || dot(a, d) >= 0.0 || dot(b, d) < 0.0 {
        return false;
    }
    (a + d * (-dot(a, d) / long)).length() <= radius
}

/// After the shots of `dimension` moved and hit: those that went past a stealing Junko are hers.
pub fn steal(shots: &mut [Shot], dimension: &str) {
    let now = now();
    let Ok(mut hers) = HERS.lock() else { return };
    for (_, h) in hers.iter_mut().filter(|(_, h)| h.until > now && h.dimension == dimension) {
        for s in shots.iter_mut() {
            if s.dead || !s.solid() || s.laser != laser::NONE || s.form == form::FAMILIAR || s.owner == h.me {
                continue;
            }
            if passes(h.was, h.now, s.prev, s.pos, h.radius) {
                s.dead = true;
                h.stored = h.stored.saturating_add(1);
            }
        }
    }
}

/// Other mods' danmaku (`foreign`): where each near a stealing Junko was a tick
/// ago, by her and it.
static BULLETS: LazyLock<Mutex<HashMap<(u32, u32), V3>>> = LazyLock::new(Default::default);

/// Takes up to `room` of them that went past `h`: how many.
fn take_bullets(host: &mut dyn ServerHost, h: &Her) -> (u32, u32) {
    // As far as a fast one goes in a tick, past her reach.
    let near = crate::foreign::near(host, &h.dimension, h.now, h.radius + 5.0, h.me);
    let Ok(mut known) = BULLETS.lock() else { return (0, h.crumbs) };
    let old: HashMap<u32, V3> = known.iter().filter(|(k, _)| k.0 == h.me).map(|(k, v)| (k.1, *v)).collect();
    known.retain(|k, _| k.0 != h.me);
    let (mut took, mut crumbs) = (0, h.crumbs);
    for b in near {
        let (e, pos) = (b.entity, b.pos);
        // New to her: where its motion says it came from.
        let from = old.get(&e.id()).copied().unwrap_or(pos - b.motion);
        if passes(h.was, h.now, from, pos, h.radius) && e.remove(host, mod_api::RemovalReason::Discarded) {
            if b.arcadian {
                crumbs += 1;
                if crumbs >= ARCADIAN {
                    (took, crumbs) = (took + 1, 0);
                }
            } else {
                took += 1;
            }
        } else {
            known.insert((h.me, e.id()), pos);
        }
    }
    (took, crumbs)
}

/// The shape what she stored comes out in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Shape {
    Spear,
    Fan,
    Rings,
    Star,
    Lotus,
}

fn shape_of(stored: u32) -> Shape {
    match stored {
        0..=11 => Shape::Spear,
        12..=29 => Shape::Fan,
        30..=69 => Shape::Rings,
        70..=129 => Shape::Star,
        _ => Shape::Lotus,
    }
}

impl Shape {
    fn name(self) -> &'static str {
        match self {
            Shape::Spear => "spear",
            Shape::Fan => "fan",
            Shape::Rings => "rings",
            Shape::Star => "star",
            Shape::Lotus => "lotus",
        }
    }
}

/// How many go out, of `stored`, gathered to `share` of the time it takes.
fn count(stored: u32, share: f32, more: f32) -> u32 {
    stored.saturating_add((stored as f32 * more * share.clamp(0.0, 1.0)).round() as u32)
}

/// Point `t` (0 to 1) round a five-pointed star, across and up.
fn star(t: f64) -> (f64, f64) {
    let at = t.rem_euclid(1.0) * 10.0;
    let corner = |i: usize| {
        let far = if i % 2 == 0 { 1.0 } else { 0.42 };
        let (sin, cos) = (i as f64 * 36.0).to_radians().sin_cos();
        (sin * far, cos * far)
    };
    let i = at as usize;
    let (a, b, part) = (corner(i), corner(i + 1), at - i as f64);
    (a.0 + (b.0 - a.0) * part, a.1 + (b.1 - a.1) * part)
}

fn purify(f: &mut Fire<'_>, shape: Shape, n: u32, from: V3, look: V3, damage: f32) {
    let right = jnorm(cross(look, v3(0.0, 1.0, 0.0)));
    let right = if right.length() < 0.5 { v3(1.0, 0.0, 0.0) } else { right };
    let up = cross(right, look);
    let mut one = |way: V3, form: u8, size: f32, delay: i32, speed: f64| {
        let d = shot_full(form, color::WHITE, size, damage, delay, delay + 60, 0);
        f.shot(from, jnorm(way), 0.0, speed, speed, 0.0, V3::ZERO, d);
    };
    for i in 0..n {
        let part = f64::from(i) / f64::from(n);
        match shape {
            Shape::Spear => one(look, form::LIGHT, 0.4, i as i32 * 2, 1.8),
            Shape::Fan => {
                let turn = (f64::from(i) / f64::from(n - 1) - 0.5) * 90.0_f64.to_radians();
                one(look * turn.cos() + right * turn.sin(), form::BUTTERFLY, 0.4, 0, 1.2);
            }
            Shape::Rings => {
                let ring = f64::from(i % 3) + 1.0;
                let (sin, cos) = (part * std::f64::consts::TAU).sin_cos();
                let out = (ring * 7.0).to_radians().tan();
                one(look + (right * cos + up * sin) * out, form::CIRCLE, 0.4, (i % 3) as i32 * 3, 1.2);
            }
            Shape::Star => {
                let (x, y) = star(part);
                one(look + (right * x + up * y) * 0.45, form::STAR, 0.5, 0, 1.0);
            }
            Shape::Lotus => {
                let y = 1.0 - 2.0 * (part + 0.5 / f64::from(n));
                let (sin, cos) = (f64::from(i) * 2.399_963).sin_cos();
                let flat = (1.0 - y * y).sqrt();
                one(v3(cos * flat, y, sin * flat), form::BIG_LIGHT, 0.5, (i % 2) as i32 * 8, 0.7);
            }
        }
    }
}

/// How many shots `n` make, and what each does.
fn packed(n: u32) -> (u32, f32) {
    let shots = n.min(SHOTS_MOST);
    (shots, DAMAGE * n as f32 / shots.max(1) as f32)
}

/// What the danmaku she holds makes of all else `owner` fires.
fn held(stored: u32) -> f32 {
    1.0 + HELD_BONUS * (stored as f32 / FULL as f32).min(1.0)
}

pub fn holding(owner: u32) -> f32 {
    HERS.lock().map_or(1.0, |h| h.values().find(|h| h.me == owner).map_or(1.0, |h| held(h.stored)))
}

/// What a hit takes from `stored`.
fn loss(stored: u32) -> u32 {
    (stored / LOSS).max(LOSS_LEAST).min(stored)
}

static STRUCK: Mutex<Vec<u32>> = Mutex::new(Vec::new());

/// Something hurt `entity`.
pub fn struck(entity: u32) {
    if HERS.lock().is_ok_and(|h| h.values().any(|h| h.me == entity))
        && let Ok(mut s) = STRUCK.lock()
        && !s.contains(&entity)
    {
        s.push(entity);
    }
}

/// How many casts are left in her card, worn by `damage`.
pub fn uses(damage: u32) -> u32 {
    (CARD_USES * CARD_POINTS).saturating_sub(damage) / CARD_POINTS
}

/// Whether her heart can give her spent card a use back.
pub fn refills(host: &dyn ServerHost, me: u32) -> bool {
    crate::seiga::has_tag(host, me, AWAKE_TAG) && crate::tome::pe_now(host, me) >= CARD_PE
}

/// Puts `points` of experience into her worn cards, and says how many are left over.
pub fn recharge(host: &mut dyn ServerHost, player: u128, mut points: i32) -> i32 {
    for slot in 0..41 {
        if points <= 0 {
            break;
        }
        let place = ItemPlace::PlayerSlot { player, slot };
        let Some(stack) = place.stack(host).filter(|s| s.item().id(host) == CARD && s.damage() > 0) else { continue };
        let takes = stack.damage().min(points as u32);
        let done = host.transaction(|host, tx| place.edit(host, tx, |s| s.set_damage(stack.damage() - takes)).then_some(()).ok_or(()));
        if done.is_ok() {
            points -= takes as i32;
        }
    }
    points
}

fn bar(host: &mut dyn ServerHost, p: &Caster, text: String) {
    host.action_bar(p.uuid, Text::literal(text));
}

/// Whether `p` plays Junko (or has everyone's gifts): the one who can charge a card.
pub fn is(host: &dyn ServerHost, p: &Caster) -> bool {
    crate::seiga::has_tag(host, p.entity_id as u32, JUNKO_TAG)
}

/// Her use key clicks with a spell card: it charges until she lets go.
pub fn hold(p: &Caster, hand: Hand, item: &str) {
    let now = now();
    let Ok(mut cards) = CARDS.lock() else { return };
    let c = cards.entry(p.uuid).or_insert_with(|| Held { hand, item: item.to_owned(), ticks: 0, click: now });
    if c.hand == hand && c.item == item {
        c.click = now;
    } else if now - c.click > LET_GO {
        *c = Held { hand, item: item.to_owned(), ticks: 0, click: now };
    }
}

fn card(host: &mut dyn ServerHost, p: &Caster) {
    let now = now();
    let let_go = {
        let Ok(mut cards) = CARDS.lock() else { return };
        let Some(c) = cards.get_mut(&p.uuid) else { return };
        if now - c.click <= LET_GO {
            c.ticks = (c.ticks + 1).min(CARD_TICKS);
            let share = c.ticks * 100 / CARD_TICKS;
            drop(cards);
            bar(host, p, format!("Charging the card: {share}%"));
            return;
        }
        cards.remove(&p.uuid)
    };
    let Some(c) = let_go else { return };
    let Some(stack) = (ItemPlace::PlayerHand { player: p.uuid, hand: c.hand }).stack(host) else { return };
    if stack.item().id(host) == c.item && p.health > 0.0 {
        // A tap's own wait to be told from a hold is no charge.
        let share = c.ticks.saturating_sub(LET_GO as u32) as f32 / (CARD_TICKS - LET_GO as u32) as f32;
        crate::declare(host, p, c.hand, &stack, 1.0 + CARD_BONUS * share);
    }
}

/// Each server tick.
pub fn tick(host: &mut dyn ServerHost) {
    let now = NOW.lock().map_or(0, |mut n| {
        *n += 1;
        *n
    });
    let casters = host.casters();
    let online = |id: &u128| casters.iter().any(|p| p.uuid == *id);
    HERS.lock().ok().map(|mut h| h.retain(|id, _| online(id)));
    CARDS.lock().ok().map(|mut c| c.retain(|id, _| online(id)));
    let hurt = STRUCK.lock().map(|mut s| std::mem::take(&mut *s)).unwrap_or_default();
    for p in &casters {
        card(host, p);
        let me = p.entity_id as u32;
        let Some(e) = host.entity(me) else { continue };
        let tags = e.tags(host).unwrap_or_default();
        let mut stolen = 0;
        for t in tags.iter() {
            if let Some(n) = t.strip_prefix(STOLEN) {
                stolen += n.parse::<u32>().unwrap_or(0);
                let _ = e.remove_tag(host, t);
            }
        }
        let asked = |tag: &str| tags.iter().any(|t| t == tag);
        let (steal, fire) = (asked(STEAL_TAG), asked(PURIFY_TAG));
        for (on, tag) in [(steal, STEAL_TAG), (fire, PURIFY_TAG)] {
            if on {
                let _ = e.remove_tag(host, tag);
            }
        }
        let known = HERS.lock().ok().and_then(|h| h.get(&p.uuid).cloned());
        if known.is_none() && !steal && !fire {
            // The tag stays on a body saved while she stole.
            for t in tags.iter().filter(|t| t.starts_with(STEALING)) {
                let _ = e.remove_tag(host, t);
            }
            continue;
        }
        let mut h = known.unwrap_or_default();
        let awake = asked(AWAKE_TAG);
        let with = power(awake);
        let middle = V3::from_array(p.position) + v3(0.0, f64::from(p.eye_height) * 0.6, 0.0);
        let far = (middle - h.now).length() > 4.0 || h.dimension != p.dimension;
        h.me = me;
        h.was = if far { middle } else { h.now };
        h.now = middle;
        h.dimension.clone_from(&p.dimension);
        h.radius = with.radius;
        if h.until > now && !far {
            let (took, crumbs) = take_bullets(host, &h);
            stolen += took;
            h.crumbs = crumbs;
        }
        h.stored = h.stored.saturating_add(stolen);
        // Running into what she would steal costs her some of it.
        if hurt.contains(&me) && h.until > now && h.stored > 0 && now >= h.struck + LOSS_REST {
            let lost = loss(h.stored);
            h.stored -= lost;
            h.told = h.stored;
            h.struck = now;
            sound(host, p, "minecraft:block.glass.break", 0.8);
            bar(host, p, format!("Hit! {lost} danmaku lost, {} held", h.stored));
        }
        if p.health <= 0.0 {
            h.until = 0;
            h.gathering = None;
        }
        if steal {
            if now < h.ready && !p.rested {
                bar(host, p, format!("Steal Danmaku recharging: {}s", (h.ready - now).div_ceil(20)));
            } else {
                h.until = now + STEAL_TICKS;
                if p.game_mode != 1 {
                    h.ready = h.until + STEAL_REST;
                    hunger(host, p, STEAL_HUNGER);
                }
                sound(host, p, "minecraft:block.beacon.power_select", 1.4);
            }
        }
        if fire && h.gathering.is_none() {
            if h.stored == 0 {
                bar(host, p, "No stolen danmaku: cast Steal Danmaku first".to_owned());
            } else if !pay_levels(host, p, PURIFY_TENTHS, PURIFY_LEVELS) {
                bar(host, p, "Needs experience or VEXP".to_owned());
            } else {
                if p.game_mode != 1 {
                    hunger(host, p, PURIFY_HUNGER);
                }
                h.gathering = Some(0);
                sound(host, p, "minecraft:block.beacon.activate", 1.6);
            }
        }
        if let Some(ticks) = h.gathering {
            let ticks = ticks + 1;
            let share = (ticks as f32 / with.gather as f32).min(1.0);
            // Sneaking lets it go early.
            if share >= 1.0 || (p.sneaking && !h.sneaking) {
                let shape = shape_of(h.stored);
                let (n, each) = packed(count(h.stored, share, with.more));
                let damage = each * (1.0 + CHARGE_BONUS * share) * spell_boost(host, me);
                let look = angle(p.yaw, p.pitch);
                let from = V3::from_array(p.position) + v3(0.0, f64::from(p.eye_height), 0.0) + look * 0.8;
                crate::fire_now(&p.dimension, me, |f| purify(f, shape, n, from, look, damage));
                sound(host, p, "minecraft:entity.illusioner.cast_spell", 1.5);
                bar(host, p, format!("Purified: a {} of {n}", shape.name()));
                h.stored = 0;
                h.told = 0;
                h.gathering = None;
            } else {
                h.gathering = Some(ticks);
                bar(host, p, format!("Purifying {}: {}%", h.stored, (share * 100.0) as u32));
            }
        } else if h.until > now {
            if h.stored != h.told {
                sound(host, p, "minecraft:block.amethyst_block.chime", 1.4);
            }
            if h.stored != h.told || ((h.until - now) % 20 == 0 && now >= h.struck + 30) {
                h.told = h.stored;
                let left = (h.until - now).div_ceil(20);
                bar(host, p, format!("Stealing danmaku: {} held, {left}s", h.stored));
            }
        } else if h.until == now && now > 0 {
            bar(host, p, format!("Steal Danmaku over: {} held", h.stored));
        }
        h.sneaking = p.sneaking;
        let want = (h.until > now).then(|| format!("{STEALING}{}", (h.radius * 10.0) as u32));
        for t in tags.iter().filter(|t| t.starts_with(STEALING) && want.as_ref() != Some(t)) {
            let _ = e.remove_tag(host, t);
        }
        if let Some(w) = want
            && !tags.iter().any(|t| *t == w)
        {
            let _ = e.add_tag(host, &w);
        }
        if let Ok(mut hers) = HERS.lock() {
            hers.insert(p.uuid, h);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::vec::Rng;

    fn at(x: f64, z: f64) -> V3 {
        v3(x, 0.0, z)
    }

    #[test]
    fn only_what_goes_past_her_is_stolen() {
        let her = V3::ZERO;
        assert!(passes(her, her, at(2.0, -1.0), at(2.0, 1.0), 3.0), "past her, near");
        assert!(!passes(her, her, at(2.0, -5.0), at(2.0, -3.0), 3.0), "still coming");
        assert!(!passes(her, her, at(2.0, 1.0), at(2.0, 3.0), 3.0), "already gone by");
        assert!(!passes(her, her, at(5.0, -1.0), at(5.0, 1.0), 3.0), "too far off");
        assert!(!passes(her, her, at(1.0, 0.0), at(1.0, 0.0), 3.0), "still");
        assert!(passes(at(0.0, -1.0), at(0.0, 1.0), at(2.0, 0.0), at(2.0, 0.0), 3.0), "she runs past it");
    }

    #[test]
    fn a_fast_shot_is_not_missed_and_is_taken_once() {
        let mut taken = 0;
        for i in -5..5 {
            let z = f64::from(i) * 7.0 + 3.0;
            taken += u32::from(passes(V3::ZERO, V3::ZERO, at(2.0, z), at(2.0, z + 7.0), 3.0));
        }
        assert_eq!(taken, 1);
    }

    #[test]
    fn more_stored_is_another_shape_and_every_shot_goes_out() {
        let shapes = [1, 12, 30, 70, 130].map(shape_of);
        assert_eq!(shapes, [Shape::Spear, Shape::Fan, Shape::Rings, Shape::Star, Shape::Lotus]);
        for (stored, shape) in [(1, Shape::Spear), (12, Shape::Fan), (30, Shape::Rings), (70, Shape::Star), (120, Shape::Lotus)] {
            for look in [angle(30.0, 10.0), v3(0.0, -1.0, 0.0)] {
                let (mut out, mut rng) = (Vec::new(), Rng::new(3));
                purify(&mut Fire { out: &mut out, rng: &mut rng }, shape, stored, V3::ZERO, look, 4.0);
                assert_eq!(out.len() as u32, stored);
                assert!(out.iter().all(|s| s.motion.length().is_finite() && s.motion.length() > 0.5));
                if shape != Shape::Lotus {
                    assert!(out.iter().all(|s| dot(s.motion, look) > 0.0), "{shape:?} goes where she looks");
                }
            }
        }
    }

    #[test]
    fn a_full_store_hits_harder_and_never_floods() {
        assert_eq!(packed(12), (12, 10.0));
        assert_eq!(packed(240), (120, 20.0));
        assert_eq!(packed(2400), (120, 200.0));
        assert_eq!((held(0), held(100), held(200)), (1.0, 1.25, 1.5));
    }

    #[test]
    fn a_hit_takes_a_quarter() {
        assert_eq!((loss(200), loss(12), loss(3)), (50, 5, 3));
    }

    #[test]
    fn her_card_holds_eight() {
        assert_eq!((uses(0), uses(20), uses(141), uses(160)), (8, 7, 0, 0));
    }

    #[test]
    fn gathering_adds_half_and_an_awake_heart_doubles() {
        assert_eq!(count(20, 0.0, power(false).more), 20);
        assert_eq!(count(20, 1.0, power(false).more), 30);
        assert_eq!(count(20, 1.0, power(true).more), 40);
    }
}
