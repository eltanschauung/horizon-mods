//! Youmu's swords. The Roukanken let go at once throws a weak arc of danmaku; held first, it dashes.
//! Both are anyone's. Two Swords (Lunatic's Magic page asks with [`TWIN_TAG`]) puts a Hakurouken
//! of its own in her off hand for a while: then a click parries, and danmaku that reaches her in that
//! moment goes back to who fired it, and with the Roukanken in her other hand her phantom half goes
//! after them. While both are out the long one throws no danmaku. Touhou Mobs keeps its own
//! shots, so it reads [`PARRYING`] on her, turns them itself, and says whose they were ([`PARRIED`]).
//!
//! The first hits mobs land on her do nothing; once those are used up they come back together.

use std::collections::{HashMap, HashSet};
use std::sync::{LazyLock, Mutex};
use std::time::Duration;

use mod_api::{ActiveEffect, Hand, HostTransaction, Identifier, ItemPlace, ItemResource, ItemStack, ServerHost, Tag, Text};

use crate::items::{color, cooled, sound};
use crate::props::Drawn;
use crate::sdk::{Caster, SpellHost};
use crate::seiga::{has_tag, hunger, spell_boost};
use crate::shot::{Shot, form, laser, shot_full};
use crate::vec::{V3, angle, v3};
use crate::{grow, ray_box};

pub const TWIN_TAG: &str = "thkaguyamod.youmu_twin";
/// On her for as long as a parry lasts.
const PARRYING: &str = "thkaguyamod.parrying";
/// A shot another mod turned back for her, with its shooter's entity id after it.
const PARRIED: &str = "thkaguyamod.parried.";
const YOUMU_TAG: &str = "gensokyo_flight.perk.youmu";
const LONG: &str = "lunatic:roukanken";
const SHORT: &str = "thkaguyamod:hakurouken";
/// In the custom data of the sword the spell lends her.
const LENT: &str = "thkaguyamod_lent";
const OFF_HAND: i32 = -106;

const TWIN_TICKS: u64 = 90 * 20;
const TWIN_REST: u64 = 60 * 20;
/// The least of it, when she puts the second sword away early.
const TWIN_REST_LEAST: u64 = 5 * 20;
/// Two food points, saturation first.
const TWIN_HUNGER: i32 = 16;
/// How long a parry lasts, and from one to the next.
const WINDOW: u64 = 7;
const PARRY_REST: u64 = 30;
/// How far outside her body a parry reaches.
pub const REACH: f64 = 1.0;
const BACK_SPEED: f64 = 1.4;
const BACK_TICKS: i32 = 80;

const ARC_DAMAGE: f32 = 2.5;
const ARC_WAIT: Duration = Duration::from_millis(600);
const ARC_LEVELS: f32 = 0.02;
/// An arc asked for too soon after the last comes as soon as it can, within this many ticks.
const ARC_KEEPS: u64 = 14;
/// Let go sooner than this, the sword throws its arc; later, it dashes.
pub const DASH_HELD: i32 = 10;
/// A dash: three food points, saturation first, as a spear's Lunge III takes, and a quarter level, or twice that of VEXP first.
const DASH_HUNGER: i32 = 24;
const DASH_TENTHS: u32 = 5;
const DASH_LEVELS: f32 = 0.25;

const GHOST_TICKS: u64 = 10 * 20;
const GHOST_EVERY: u64 = 20;
const GHOST_DAMAGE: f32 = 3.0;
const GHOST_LEASH: f64 = 48.0;

/// The hits she shrugs off, how long until they are back once all are used, and how long after one
/// nothing else lands: as after any hit.
pub const GUARDS: u8 = 2;
const GUARD_REST: u64 = 100 * 20;
const GUARD_GRACE: u64 = 10;

#[derive(Default)]
struct Parry {
    until: u64,
    ready: u64,
}

impl Parry {
    /// A click at tick `now`: whether it parries. However fast they come, each counts once the last
    /// parry has rested; `rested`: once it is over.
    fn click(&mut self, now: u64, rested: bool) -> bool {
        let opens = now >= if rested { self.until } else { self.ready };
        if opens {
            self.until = now + WINDOW;
            self.ready = now + PARRY_REST;
        }
        opens
    }
}

struct Ghost {
    me: u32,
    dimension: String,
    at: V3,
    way: V3,
    target: u32,
    until: u64,
    clock: u64,
    boost: f32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Guard {
    left: u8,
    back: u64,
    grace: u64,
}

impl Default for Guard {
    fn default() -> Self {
        Guard { left: GUARDS, back: 0, grace: 0 }
    }
}

impl Guard {
    /// A mob's hit at tick `now`: whether it does nothing, and whether that used one up.
    fn take(&mut self, now: u64) -> (bool, bool) {
        if now < self.grace {
            return (true, false);
        }
        if self.left == 0 {
            return (false, false);
        }
        self.left -= 1;
        self.grace = now + GUARD_GRACE;
        if self.left == 0 {
            self.back = now + GUARD_REST;
        }
        (true, true)
    }

    /// Whether they have just come back.
    fn rest(&mut self, now: u64) -> bool {
        let back = self.left == 0 && now >= self.back;
        if back {
            self.left = GUARDS;
        }
        back
    }
}

#[derive(Default)]
struct State {
    now: u64,
    twin: HashMap<u128, u64>,
    ready: HashMap<u128, u64>,
    parry: HashMap<u128, Parry>,
    /// Entity ids that parry now.
    open: HashSet<u32>,
    /// Shots turned back since the last tick: by whom, and whose they were.
    turned: Vec<(u32, u32)>,
    ghosts: HashMap<u128, Ghost>,
    /// Arcs asked for too soon, and until when each is still thrown.
    arcs: HashMap<u128, u64>,
    /// What the PE paid as the swords were drawn makes of her phantom half's hits.
    boost: HashMap<u128, f32>,
    /// Youmus online by entity id, every player online, and the hits each Youmu has left.
    hers: HashMap<u32, u128>,
    players: HashSet<u32>,
    guards: HashMap<u128, Guard>,
    voided: Vec<(u128, u8)>,
}

static STATE: LazyLock<Mutex<State>> = LazyLock::new(Default::default);

fn lent(stack: &ItemStack) -> bool {
    stack.components().is_some_and(|c| match c.as_nbt().get(&"minecraft:custom_data".into()) {
        Some(Tag::Compound(d)) => d.get(&LENT.into()).is_some(),
        _ => false,
    })
}

/// The rest after `left` ticks of the swords were given up.
fn rest_after(left: u64) -> u64 {
    (TWIN_REST * (TWIN_TICKS - left.min(TWIN_TICKS)) / TWIN_TICKS).max(TWIN_REST_LEAST)
}

fn twin(uuid: u128) -> bool {
    STATE.lock().is_ok_and(|s| s.twin.get(&uuid).is_some_and(|t| s.now < *t))
}

/// From the inventory tick: a lent sword anywhere but in her off hand while the spell lasts is gone.
pub fn carried(host: &mut dyn ServerHost, slot: i32, stack: &ItemStack) -> bool {
    if !lent(stack) {
        return false;
    }
    let Some(player) = host.players().acting_player().map(|p| p.uuid()) else { return true };
    if slot != OFF_HAND || !twin(player) {
        clear(host, player, slot);
    }
    true
}

fn clear(host: &mut dyn ServerHost, player: u128, slot: i32) {
    let place = ItemPlace::PlayerSlot { player, slot };
    let Some(stack) = place.stack(host).filter(lent) else { return };
    let _ = host.transaction(|host, tx| {
        (place.extract(host, tx, &ItemResource::of(&stack), stack.count()) == stack.count()).then_some(()).ok_or(())
    });
}

/// Puts the lent sword in her empty off hand.
fn lend(host: &mut dyn ServerHost, player: u128) -> bool {
    let Some(key) = Identifier::parse_namespaced(SHORT).and_then(|id| host.item_key(&id)) else { return false };
    let Some(mut sword) = ItemStack::new(key, 1) else { return false };
    let mut patch = sword.components().map(|c| c.as_nbt().clone()).unwrap_or_default();
    let mut data = mod_api::Compound::default();
    data.insert(LENT.into(), Tag::Byte(1));
    patch.insert("minecraft:custom_data".into(), Tag::Compound(data));
    let _ = sword.set_components(patch);
    if !lent(&sword) {
        return false;
    }
    let place = ItemPlace::PlayerSlot { player, slot: OFF_HAND };
    host.transaction(|host, tx| (place.insert(host, tx, &ItemResource::of(&sword), 1) == 1).then_some(()).ok_or(())).is_ok()
}

/// Moves what is in her off hand to an empty slot: false with no room for it.
fn free_hand(host: &mut dyn ServerHost, player: u128) -> bool {
    let off = ItemPlace::PlayerSlot { player, slot: OFF_HAND };
    let Some(stack) = off.stack(host).filter(|s| s.count() > 0) else { return true };
    let Some(slot) = (0..36).rev().find(|slot| (ItemPlace::PlayerSlot { player, slot: *slot }).stack(host).is_none_or(|s| s.count() == 0)) else {
        return false;
    };
    let (to, all, what) = (ItemPlace::PlayerSlot { player, slot }, stack.count(), ItemResource::of(&stack));
    host.transaction(|host, tx| {
        (off.extract(host, tx, &what, all) == all && to.insert(host, tx, &what, all) == all).then_some(()).ok_or(())
    })
    .is_ok()
}

fn say(host: &mut dyn ServerHost, p: &Caster, text: impl Into<String>) {
    host.action_bar(p.uuid, Text::literal(text.into()));
}

/// `item` used from `hand`: whether that is all it does.
pub fn used(host: &mut dyn ServerHost, hand: Hand, item: &str, stack: &ItemStack) -> bool {
    let off = item == SHORT && hand == Hand::Off && lent(stack);
    if !off && (item != LONG || hand != Hand::Main) {
        return false;
    }
    let Some(p) = host.acting_caster() else { return false };
    if !twin(p.uuid) {
        return off;
    }
    let opens = {
        let Ok(mut s) = STATE.lock() else { return true };
        let now = s.now;
        let opens = s.parry.entry(p.uuid).or_default().click(now, p.rested);
        if opens {
            s.open.insert(p.entity_id as u32);
        }
        opens
    };
    if opens {
        if let Some(e) = host.entity(p.entity_id as u32) {
            let _ = e.add_tag(host, PARRYING);
        }
        sound(host, &p, "minecraft:item.trident.return", 1.7);
    }
    true
}

fn poor(host: &mut dyn ServerHost, p: &Caster) {
    if cooled(p.uuid, "youmu_xp", Duration::from_secs(2)) {
        say(host, p, "Needs experience or VEXP");
    }
}

/// The long sword let go after `held` ticks: its arc, or how far it dashes, once paid for.
pub fn let_go(host: &mut dyn ServerHost, p: &Caster, held: i32) -> Option<f64> {
    if held < DASH_HELD {
        if !twin(p.uuid) {
            arc(host, p);
        }
        return None;
    }
    if p.game_mode != 1 {
        if !crate::seiga::pay_levels(host, p, DASH_TENTHS, DASH_LEVELS) {
            poor(host, p);
            return None;
        }
        hunger(host, p, DASH_HUNGER);
    }
    crate::endure::wear(host, p, Hand::Main);
    Some(f64::from(held.min(20)) * 0.15)
}

/// A weak arc of danmaku. The caller has the sword's enchantments in force.
fn arc(host: &mut dyn ServerHost, p: &Caster) {
    if !cooled(p.uuid, "youmu_arc", ARC_WAIT) {
        if let Ok(mut s) = STATE.lock() {
            let until = s.now + ARC_KEEPS;
            s.arcs.entry(p.uuid).or_insert(until);
        }
        return;
    }
    if p.game_mode != 1 && !crate::gun::pay(host, p, ARC_LEVELS) {
        return poor(host, p);
    }
    crate::endure::wear(host, p, Hand::Main);
    let from = V3::from_array(p.position) + v3(0.0, f64::from(p.eye_height) - 0.15, 0.0) + angle(p.yaw, p.pitch) * 0.8;
    crate::fire_now(&p.dimension, p.entity_id as u32, |f| {
        for i in -2..=2 {
            let d = shot_full(form::LIGHT, if i == 0 { color::WHITE } else { color::GREEN }, 0.25, ARC_DAMAGE, 0, 24, 0);
            f.shot(from, angle(p.yaw + i as f32 * 9.0, p.pitch), 0.0, 1.2, 1.2, 0.0, V3::ZERO, d);
        }
    });
    sound(host, p, "minecraft:entity.player.attack.sweep", 1.5);
}

/// Whether what goes from `prev` to `pos`, `half` wide, reaches the box of one who parries.
pub fn reaches(prev: V3, pos: V3, half: f64, body: [[f64; 3]; 2]) -> bool {
    let way = pos - prev;
    let long = way.length();
    let dir = if long > 1e-9 { way * (1.0 / long) } else { v3(0.0, 1.0, 0.0) };
    ray_box(prev, dir, long.max(1e-6), grow(body, REACH + half)).is_some()
}

/// Sends `s` back from `me` to `to`: hers now, the same shot, flying straight.
fn turn_back(s: &mut Shot, me: u32, to: V3) {
    let way = to - s.pos;
    let way = if way.length() > 1e-6 { way.normalize() } else { -s.angle };
    let speed = s.speed().max(BACK_SPEED);
    s.owner = me;
    s.by_player = true;
    s.card = false;
    s.prev = s.pos;
    s.angle = way;
    s.motion = way * speed;
    (s.limit, s.accel, s.gravity) = (speed, 0.0, V3::ZERO);
    (s.rot_speed, s.special) = (0.0, 0);
    s.end = s.ticks + BACK_TICKS;
    s.dirty = true;
}

/// Whether `id` parries now.
pub fn parries(id: u32) -> bool {
    STATE.lock().is_ok_and(|s| s.open.contains(&id))
}

/// Before the shots of a tick hit: those that reach one who parries go back.
pub fn parry(shots: &mut [Shot], bodies: &[(u32, String, [[f64; 3]; 2])]) {
    let Ok(mut s) = STATE.lock() else { return };
    if s.open.is_empty() {
        return;
    }
    let open: Vec<_> = bodies.iter().filter(|(id, _, _)| s.open.contains(id)).collect();
    for shot in shots.iter_mut() {
        if shot.dead || !shot.solid() || shot.laser != laser::NONE || shot.form == form::FAMILIAR {
            continue;
        }
        let Some((me, _, _)) = open.iter().find(|(id, _, b)| *id != shot.owner && reaches(shot.prev, shot.pos, f64::from(shot.size) * 0.5, *b)) else {
            continue;
        };
        let whose = shot.owner;
        let to = bodies.iter().find(|(id, _, _)| *id == whose).map_or(shot.pos - shot.angle, |(_, _, b)| crate::middle(*b));
        turn_back(shot, *me, to);
        s.turned.push((*me, whose));
    }
}

/// From the damage hook: whether a hit of `amount` by `causing` on `victim` does nothing.
pub fn voids(victim: u32, causing: i32, kind: &str, amount: f32) -> bool {
    if causing <= 0 || causing as u32 == victim || amount <= 0.0 || matches!(kind, "minecraft:generic_kill" | "minecraft:out_of_world") {
        return false;
    }
    let Ok(mut s) = STATE.lock() else { return false };
    if s.players.contains(&(causing as u32)) {
        return false;
    }
    let Some(uuid) = s.hers.get(&victim).copied() else { return false };
    let now = s.now;
    let g = s.guards.entry(uuid).or_default();
    let (nothing, used) = g.take(now);
    let left = g.left;
    if used {
        s.voided.push((uuid, left));
    }
    nothing
}

fn cast(host: &mut dyn ServerHost, p: &Caster, now: u64) {
    let wait = STATE.lock().ok().and_then(|s| s.ready.get(&p.uuid).copied()).unwrap_or(0);
    if now < wait && !(p.rested && !twin(p.uuid)) {
        say(host, p, format!("Two Swords recharging: {}s", (wait - now).div_ceil(20)));
        return;
    }
    if !free_hand(host, p.uuid) {
        say(host, p, "Make room in your inventory for what is in your off hand");
        return;
    }
    if !lend(host, p.uuid) {
        return;
    }
    if p.game_mode != 1 {
        hunger(host, p, TWIN_HUNGER);
    }
    let boost = spell_boost(host, p.entity_id as u32);
    if let Ok(mut s) = STATE.lock() {
        s.twin.insert(p.uuid, now + TWIN_TICKS);
        s.boost.insert(p.uuid, boost);
        if p.game_mode != 1 {
            s.ready.insert(p.uuid, now + TWIN_TICKS + TWIN_REST);
        }
    }
    sound(host, p, "minecraft:item.armor.equip_netherite", 1.3);
    say(host, p, "Two Swords: right click parries danmaku");
}

/// Whether the long sword, not worn out, is in `player`'s main hand.
fn long_in_hand(host: &mut dyn ServerHost, player: u128) -> bool {
    let hand = ItemPlace::PlayerHand { player, hand: Hand::Main };
    hand.stack(host).is_some_and(|s| crate::moved::id(host, &s) == LONG && !crate::endure::spent(host, &s))
}

/// Each server tick.
pub fn tick(host: &mut dyn ServerHost, drawn: &mut Vec<(String, Drawn)>) {
    let casters = host.casters();
    let (now, mut turned, voided) = {
        let Ok(mut s) = STATE.lock() else { return };
        s.now += 1;
        s.hers.clear();
        s.players = casters.iter().map(|p| p.entity_id as u32).collect();
        (s.now, std::mem::take(&mut s.turned), std::mem::take(&mut s.voided))
    };
    for p in &casters {
        let me = p.entity_id as u32;
        let Some(e) = host.entity(me) else { continue };
        let tags = e.tags(host).unwrap_or_default();
        let on = |tag: &str| tags.iter().any(|t| t == tag);
        let (youmu, asked) = (on(YOUMU_TAG), on(TWIN_TAG));
        for t in tags.iter() {
            if let Some(id) = t.strip_prefix(PARRIED) {
                turned.extend(id.parse().ok().map(|id: u32| (me, id)));
                let _ = e.remove_tag(host, t);
            }
        }
        let waiting = STATE.lock().ok().and_then(|mut s| s.arcs.remove(&p.uuid));
        if let Some(until) = waiting.filter(|until| now < *until && !twin(p.uuid)) {
            if long_in_hand(host, p.uuid) {
                let _enchants = crate::enchants::scope(host, p, LONG);
                arc(host, p);
                // Still too soon: it keeps the time it had.
                if let Ok(mut s) = STATE.lock()
                    && let Some(kept) = s.arcs.get_mut(&p.uuid)
                {
                    *kept = until;
                }
            }
        }
        if asked {
            let _ = e.remove_tag(host, TWIN_TAG);
            cast(host, p, now);
        }
        let (over, open, back) = {
            let Ok(mut s) = STATE.lock() else { return };
            if youmu {
                s.hers.insert(me, p.uuid);
            }
            let over = s.twin.get(&p.uuid).is_some_and(|t| now >= *t || p.health <= 0.0);
            if over {
                s.twin.remove(&p.uuid);
                s.boost.remove(&p.uuid);
            }
            let open = !over && s.parry.get(&p.uuid).is_some_and(|a| now <= a.until && a.until > 0);
            if !open {
                s.open.remove(&me);
            }
            (over, open, s.guards.get_mut(&p.uuid).is_some_and(|g| g.rest(now)))
        };
        if open {
            turned.extend(turn_foreign(host, p, e).into_iter().map(|whose| (me, whose)));
        }
        if !open && on(PARRYING) {
            let _ = e.remove_tag(host, PARRYING);
        }
        if over {
            say(host, p, "Your second sword fades");
        } else if twin(p.uuid) && !(ItemPlace::PlayerSlot { player: p.uuid, slot: OFF_HAND }).stack(host).is_some_and(|s| lent(&s)) {
            // She put it away: it ends here, and what she had left of it comes off the wait.
            let rest = {
                let Ok(mut s) = STATE.lock() else { return };
                let rest = rest_after(s.twin.remove(&p.uuid).map_or(0, |t| t.saturating_sub(now)));
                s.boost.remove(&p.uuid);
                s.parry.remove(&p.uuid);
                s.open.remove(&me);
                if p.game_mode != 1 {
                    s.ready.insert(p.uuid, now + rest);
                }
                rest
            };
            let _ = e.remove_tag(host, PARRYING);
            sound(host, p, "minecraft:item.armor.equip_netherite", 0.8);
            say(host, p, format!("Second sword put away: Two Swords again in {}s", rest.div_ceil(20)));
        }
        if back && youmu {
            sound(host, p, "minecraft:block.amethyst_block.resonate", 1.4);
            say(host, p, "Your guard is back: the next 2 hits do nothing");
        }
    }
    for (uuid, left) in voided {
        if let Some(p) = casters.iter().find(|p| p.uuid == uuid) {
            sound(host, p, "minecraft:item.shield.block", 1.5);
            say(host, p, if left == 0 { "Hit voided: your guard is back in 100s".to_owned() } else { format!("Hit voided: {left} left") });
        }
    }
    // One sound and one ghost however many went back together.
    let mut heard = HashSet::new();
    for (me, whose) in turned {
        let Some(p) = casters.iter().find(|p| p.entity_id as u32 == me) else { continue };
        if heard.insert(me) {
            sound(host, p, "minecraft:entity.breeze.deflect", 1.3);
        }
        if whose != me && long_in_hand(host, p.uuid) {
            haunt(p, whose, now);
        }
    }
    ghosts(host, &casters, now, drawn);
}

/// Turns back what other mods' danmaku reaches her this tick or the next: whose they were.
fn turn_foreign(host: &mut dyn ServerHost, p: &Caster, e: mod_api::EntityRef) -> Vec<u32> {
    let Some(body) = e.bounding_box(host) else { return Vec::new() };
    let mut whose = Vec::new();
    for b in crate::foreign::near(host, &p.dimension, crate::middle(body), REACH + 5.0, p.entity_id as u32) {
        if !reaches(b.pos, b.pos + b.motion, 0.15, body) {
            continue;
        }
        let owner = b.owner.and_then(|id| host.entity(id)).and_then(|o| o.bounding_box(host));
        let to = owner.map_or(b.pos - b.motion, crate::middle);
        if crate::foreign::send(host, &b, e, to, BACK_SPEED) {
            whose.push(b.owner.unwrap_or(p.entity_id as u32));
        }
    }
    whose
}

/// Her phantom half goes after `target`, for the whole while again.
fn haunt(p: &Caster, target: u32, now: u64) {
    let Ok(mut s) = STATE.lock() else { return };
    let at = V3::from_array(p.position) + v3(0.0, f64::from(p.eye_height), 0.0);
    let boost = s.boost.get(&p.uuid).copied().unwrap_or(1.0);
    let g = s.ghosts.entry(p.uuid).or_insert_with(|| Ghost {
        me: p.entity_id as u32,
        dimension: p.dimension.clone(),
        at,
        way: V3::ZERO,
        target,
        until: 0,
        clock: 0,
        boost,
    });
    g.target = target;
    g.boost = boost;
    g.until = now + GHOST_TICKS;
}

/// A tick's flight from `from` to `to`.
pub fn fly(from: V3, to: V3) -> V3 {
    let way = to - from;
    let d = way.length();
    let step = (d * 0.25).clamp(0.08, 1.2);
    if d <= step { to } else { from + way * (step / d) }
}

fn ghosts(host: &mut dyn ServerHost, casters: &[Caster], now: u64, drawn: &mut Vec<(String, Drawn)>) {
    let all = STATE.lock().map(|mut s| std::mem::take(&mut s.ghosts)).unwrap_or_default();
    for (uuid, mut g) in all {
        let here = casters.iter().any(|p| p.uuid == uuid && p.entity_id as u32 == g.me && p.dimension == g.dimension && p.health > 0.0);
        if !here || now >= g.until {
            continue;
        }
        let foe = host.entity(g.target).and_then(|e| {
            host.living(e)?.health(host).filter(|h| *h > 0.0)?;
            Some((e, crate::bodies(host, &g.dimension).into_iter().find(|(id, _, _)| *id == g.target)?.2))
        });
        // What it was sent after is dead or gone: so is it.
        let Some((e, b)) = foe else { continue };
        g.clock += 1;
        let mid = crate::middle(b);
        let wide = (b[1][0] - b[0][0]).max(b[1][2] - b[0][2]);
        if (mid - g.at).length() > GHOST_LEASH {
            continue;
        }
        let a = g.clock as f64 * 0.22;
        let to = mid + v3(a.cos() * (wide * 0.5 + 0.7), 0.3 + (a * 1.7).sin() * 0.4, a.sin() * (wide * 0.5 + 0.7));
        let was = g.at;
        g.at = fly(was, to);
        g.way = g.way * 0.6 + (g.at - was) * 0.4;
        if (g.at - mid).length() < wide * 0.5 + 2.0 && g.clock.is_multiple_of(GHOST_EVERY) {
            let damage = GHOST_DAMAGE * g.boost;
            let _ = host.hurt_in(&g.dimension, g.target, damage, "minecraft:mob_attack", Some(g.me));
            if let (Some(l), Some(key)) = (host.living(e), host.effect_key("minecraft:slowness")) {
                l.add_effect(host, &ActiveEffect::new(key, 40, 1, false, true, true));
            }
            if let Some(l) = host.level(&g.dimension) {
                l.play_sound(host, "minecraft:entity.vex.charge", g.at.array(), mod_api::SoundSource::Players, 0.4, 1.6);
            }
        }
        drawn.push((g.dimension.clone(), Drawn::Ghost { owner: g.me, at: g.at, way: g.way }));
        if let Ok(mut s) = STATE.lock() {
            s.ghosts.insert(uuid, g);
        }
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
    fn swords_put_away_early_are_back_sooner() {
        assert_eq!(rest_after(0), TWIN_REST);
        assert_eq!(rest_after(TWIN_TICKS / 2), TWIN_REST / 2);
        assert_eq!(rest_after(TWIN_TICKS), TWIN_REST_LEAST);
    }

    #[test]
    fn two_hits_do_nothing_then_both_come_back() {
        let mut g = Guard::default();
        assert_eq!(g.take(100), (true, true));
        // The same blow's next ticks use nothing up.
        assert_eq!(g.take(105), (true, false));
        assert!(!g.rest(5000));
        assert_eq!(g.take(5000), (true, true));
        assert_eq!(g.take(5010), (false, false));
        assert!(!g.rest(5000 + GUARD_REST - 1));
        assert!(g.rest(5000 + GUARD_REST));
        assert_eq!(g.left, GUARDS);
    }

    #[test]
    fn only_a_mobs_hit_is_voided() {
        {
            let mut s = STATE.lock().unwrap();
            s.hers.insert(88_001, 88);
            s.players.extend([88_001, 88_002]);
        }
        assert!(!voids(88_001, 0, "minecraft:fall", 5.0));
        assert!(!voids(88_001, 88_002, "minecraft:player_attack", 5.0));
        assert!(!voids(88_001, 88_001, "minecraft:thrown", 5.0));
        assert!(!voids(88_009, 88_005, "minecraft:mob_attack", 5.0));
        assert!(voids(88_001, 88_005, "minecraft:mob_attack", 5.0));
    }

    #[test]
    fn a_parried_shot_goes_back_to_who_fired_it() {
        let mut out = Vec::new();
        let mut rng = crate::vec::Rng::new(5);
        let mut f = crate::pattern::Fire { out: &mut out, rng: &mut rng };
        let d = shot_full(form::SMALL, color::RED, 0.5, 4.0, 0, 40, 0);
        f.shot(v3(0.0, 1.0, 0.0), v3(1.0, 0.0, 0.0), 0.0, 0.5, 0.5, 0.0, V3::ZERO, d);
        let mut s = out.pop().unwrap();
        (s.owner, s.pos) = (7, v3(9.0, 1.0, 0.0));
        turn_back(&mut s, 3, v3(0.0, 1.0, 0.0));
        assert_eq!((s.owner, s.damage, s.color), (3, 4.0, color::RED));
        for _ in 0..7 {
            assert!(s.step());
        }
        assert!(s.pos.x < 0.5 && (s.pos.y - 1.0).abs() < 1e-6, "{:?}", s.pos);
    }

    #[test]
    fn quick_clicks_parry_as_often_as_slow_ones() {
        for gap in [1, 3, 4, 5, 6, 10, 30] {
            let mut a = Parry::default();
            let opened = (0..=300).step_by(gap).filter(|now| a.click(100 + now, false)).count();
            assert!((9..=11).contains(&opened), "every {gap} ticks: {opened}");
        }
        let mut a = Parry::default();
        assert!(a.click(100, true) && !a.click(103, true) && a.click(100 + WINDOW, true));
    }

    #[test]
    fn a_parry_reaches_a_block_round_her() {
        let b = [[-0.3, 0.0, -0.3], [0.3, 1.8, 0.3]];
        assert!(reaches(v3(5.0, 1.0, 0.0), v3(1.2, 1.0, 0.0), 0.0, b));
        assert!(!reaches(v3(5.0, 1.0, 0.0), v3(1.6, 1.0, 0.0), 0.0, b));
        assert!(!reaches(v3(5.0, 1.0, 3.0), v3(-5.0, 1.0, 3.0), 0.0, b));
    }

    #[test]
    fn the_ghost_catches_up() {
        let (mut at, to) = (V3::ZERO, v3(20.0, 3.0, -4.0));
        for _ in 0..60 {
            at = fly(at, to);
        }
        assert!((at - to).length() < 1e-6);
    }
}
