//! Momiji's Wolf Shield as a real shield: while it is up she holds a Wolf Shield (a vanilla shield,
//! named and marked) in her offhand, and only while she raises it does it block everything. What
//! her offhand held goes to her first free inventory slot (her feet when there is none) and comes
//! back to the offhand when the shield goes down. A Wolf Shield found on anyone whose shield is
//! not up is taken away.

use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU32, Ordering::Relaxed};
use std::sync::{LazyLock, Mutex};

use mod_api::{ActiveEffect, Compound, EntityRef, Hand, HostTransaction, Identifier, ItemPlace, ItemResource, ItemStack, PlayerRef, ServerHost, SoundSource, Tag};

const MARK: &str = "gensokyo_flight_wolf_shield";
const SHIELD: &str = "minecraft:shield";
/// How it looks: the vanilla shield's shape, in quartz (`assets/gensokyo_flight_native/items`).
const LOOK: &str = "gensokyo_flight_native:wolf_shield";
/// The player's main inventory: hotbar and the three rows.
const SLOTS: i32 = 36;

/// Per player: where the offhand's item went, and what it was.
static MOVED: LazyLock<Mutex<HashMap<u128, (i32, ItemResource, u32)>>> = LazyLock::new(Default::default);

fn text(s: &str, color: &str) -> Tag {
    let mut t = Compound::new();
    t.insert("text".into(), Tag::String(s.into()));
    t.insert("color".into(), Tag::String(color.into()));
    t.insert("italic".into(), Tag::Byte(0));
    Tag::Compound(t)
}

fn shield_stack(host: &dyn ServerHost) -> Option<ItemStack> {
    let key = host.item_key(&Identifier::parse(SHIELD).ok()?)?;
    let mut stack = ItemStack::new(key, 1)?;
    let mut data = Compound::new();
    data.insert(MARK.into(), Tag::Byte(1));
    let mut patch = Compound::new();
    patch.insert("minecraft:item_name".into(), text("Wolf Shield", "#D8D8E8"));
    patch.insert("minecraft:custom_data".into(), Tag::Compound(data));
    patch.insert("minecraft:item_model".into(), Tag::String(LOOK.into()));
    patch.insert("minecraft:unbreakable".into(), Tag::Compound(Compound::new()));
    stack.apply_components(&patch).ok()?;
    Some(stack)
}

pub fn is_wolf_shield(host: &dyn ServerHost, stack: &ItemStack) -> bool {
    if stack.item().id(host) != SHIELD {
        return false;
    }
    stack.components().is_some_and(|c| {
        let n = c.as_nbt();
        ["minecraft:custom_data", "custom_data"]
            .iter()
            .any(|k| matches!(n.get(&(*k).into()), Some(Tag::Compound(d)) if d.get(&MARK.into()).is_some()))
    })
}

fn slot(player: u128, i: i32) -> ItemPlace {
    ItemPlace::PlayerSlot { player, slot: i }
}

fn off(player: u128) -> ItemPlace {
    ItemPlace::PlayerHand { player, hand: Hand::Off }
}

fn take_all(host: &mut dyn ServerHost, place: &ItemPlace) -> Option<(ItemResource, u32)> {
    let stack = place.stack(host)?;
    let resource = ItemResource::of(&stack);
    let n = stack.count();
    let took = host.transaction(|host, tx| Ok::<_, ()>(place.extract(host, tx, &resource, n))).unwrap_or(0);
    (took > 0).then_some((resource, took))
}

fn put(host: &mut dyn ServerHost, place: &ItemPlace, resource: &ItemResource, n: u32) -> u32 {
    host.transaction(|host, tx| Ok::<_, ()>(place.insert(host, tx, resource, n))).unwrap_or(0)
}

fn drop_at_feet(host: &mut dyn ServerHost, player: u128, resource: &ItemResource, n: u32) {
    let Some(p) = host.player(player) else { return };
    let e = p.entity();
    if let (Some(level), Some(at), Some(stack)) = (e.level(host), e.position(host), resource.to_stack(n)) {
        let _ = level.spawn_item(host, at[0], at[1] + 0.5, at[2], stack, 10);
    }
}

/// The shield goes up: the offhand's item moved aside, the Wolf Shield in its place.
pub fn raise(host: &mut dyn ServerHost, player: u128) {
    let hand = off(player);
    if let Some((resource, n)) = take_all(host, &hand) {
        let free = (0..SLOTS).find(|i| slot(player, *i).stack(host).is_none());
        match free {
            Some(i) if put(host, &slot(player, i), &resource, n) == n => {
                MOVED.lock().ok().map(|mut m| m.insert(player, (i, resource, n)));
            }
            _ => drop_at_feet(host, player, &resource, n),
        }
    }
    if let Some(shield) = shield_stack(host) {
        let resource = ItemResource::of(&shield);
        put(host, &hand, &resource, 1);
    }
}

/// Every Wolf Shield the player carries, taken away.
fn take_shields(host: &mut dyn ServerHost, player: u128) -> bool {
    let mut found = false;
    let places: Vec<ItemPlace> = std::iter::once(off(player)).chain((0..SLOTS).map(|i| slot(player, i))).collect();
    for place in places {
        if place.stack(host).is_some_and(|s| is_wolf_shield(host, &s)) {
            found |= take_all(host, &place).is_some();
        }
    }
    found
}

/// The shield goes down: the Wolf Shield taken, and the offhand's item back from where it went.
pub fn lower(host: &mut dyn ServerHost, player: u128) {
    take_shields(host, player);
    let Some((i, resource, n)) = MOVED.lock().ok().and_then(|mut m| m.remove(&player)) else { return };
    let from = slot(player, i);
    let same = from.stack(host).is_some_and(|s| ItemResource::of(&s) == resource);
    if !same || off(player).stack(host).is_some() {
        return;
    }
    if let Some((r, got)) = take_all(host, &from) {
        let back = put(host, &off(player), &r, got);
        if back < got {
            put(host, &from, &r, got - back);
        }
    }
    let _ = n;
}

/// Each second, for a player whose shield is not up: any Wolf Shield they still carry (after a
/// crash or a relog) taken away, and their offhand's item given back.
pub fn tidy(host: &mut dyn ServerHost, player: u128) {
    let moved = MOVED.lock().is_ok_and(|m| m.contains_key(&player));
    if moved || take_shields(host, player) {
        lower(host, player);
    }
}

/// Asks the server for a ram.
pub const RAM: &str = "gensokyo_flight_native:ram";
/// Tenths of VEXP (or twentieths of a level) a ram takes, and its exhaustion.
pub const RAM_STEPS: u32 = 4;
pub const RAM_EXHAUSTION: f32 = 3.0;
/// Ticks between two rams, and how long one strikes what it meets.
const RAM_REST: u64 = 30;
const RAM_TICKS: u64 = 8;
const RAM_PUSH: f64 = 1.5;
const RAM_DAMAGE: f32 = 8.0;
const RAM_THROW: [f64; 2] = [1.1, 0.35];
const RAM_REACH: f64 = 1.1;
/// The off hand among a player's slots.
const OFFHAND: usize = 40;

struct Ram {
    since: u64,
    way: [f64; 2],
    hit: HashSet<u32>,
}

/// Server: who walks at full speed behind the shield, and each player's last ram, by entity.
static STRIDES: LazyLock<Mutex<HashSet<u128>>> = LazyLock::new(Default::default);
static RAMS: LazyLock<Mutex<HashMap<i32, Ram>>> = LazyLock::new(Default::default);
/// A ram is dealing its damage: it is paid for already.
static BASHING: AtomicBool = AtomicBool::new(false);
/// Client: what the server last said of the shield, clicks while it is up, sneak held, a ram to ask for.
static TOLD: AtomicU8 = AtomicU8::new(0);
static CLICKS: AtomicU32 = AtomicU32::new(0);
static SNEAK: AtomicBool = AtomicBool::new(false);
static ASK: AtomicBool = AtomicBool::new(false);

thread_local! {
    static LIGHT: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// The player whose steps the server is about to walk again, and the slot of what they are using.
pub fn replays(using: Option<(u128, usize)>) {
    LIGHT.set(using.is_some_and(|(player, slot)| slot == OFFHAND && STRIDES.lock().is_ok_and(|s| s.contains(&player))));
}

/// Whether that is a Wolf Shield that weighs nothing: said once for each [`replays`].
pub fn light() -> bool {
    LIGHT.replace(false)
}

pub fn set_strides(player: u128, on: bool) {
    if let Ok(mut s) = STRIDES.lock() {
        if on { s.insert(player); } else { s.remove(&player); }
    }
}

/// Client: whether the item in use in `slot` is the shield, weighing nothing.
pub fn weightless(slot: usize) -> bool {
    slot == OFFHAND && TOLD.load(Relaxed) & 3 == 3
}

pub fn told(shielding: u8) {
    TOLD.store(shielding, Relaxed);
}

pub fn sneaks(on: bool) {
    SNEAK.store(on, Relaxed);
}

/// The attack button went down.
pub fn clicked() {
    if TOLD.load(Relaxed) & 1 != 0 {
        CLICKS.fetch_add(1, Relaxed);
    }
}

/// The clicks since the last tick, for the shield raised in `slot`: the game itself drops them.
pub fn clicks(slot: Option<usize>) -> u32 {
    let n = CLICKS.swap(0, Relaxed);
    if slot == Some(OFFHAND) && TOLD.load(Relaxed) & 1 != 0 { n.min(4) } else { 0 }
}

/// Whether a strike now is a ram, which is then asked for.
pub fn rams() -> bool {
    let ram = SNEAK.load(Relaxed) && TOLD.load(Relaxed) & 1 != 0;
    if ram {
        ASK.store(true, Relaxed);
    }
    ram
}

pub fn take_ram() -> bool {
    ASK.swap(false, Relaxed)
}

pub fn bashing() -> bool {
    BASHING.load(Relaxed)
}

pub fn rested(id: i32, tick: u64) -> bool {
    RAMS.lock().is_ok_and(|r| r.get(&id).is_none_or(|r| tick >= r.since + RAM_REST))
}

fn sound(host: &mut dyn ServerHost, e: EntityRef, id: &str, pitch: f32) {
    if let (Some(level), Some(at)) = (e.level(host), e.position(host)) {
        level.play_sound(host, id, at, SoundSource::Players, 1.0, pitch);
    }
}

/// She throws herself ahead behind the shield; [`ramming`] strikes what she meets.
pub fn ram(host: &mut dyn ServerHost, p: PlayerRef, tick: u64) {
    let e = p.entity();
    let yaw = f64::from(e.rotation(host).map_or(0.0, |r| r[0])).to_radians();
    let way = [-yaw.sin(), yaw.cos()];
    if let Ok(mut r) = RAMS.lock() {
        r.retain(|_, r| tick < r.since + RAM_REST);
        r.insert(e.id() as i32, Ram { since: tick, way, hit: HashSet::new() });
    }
    let _ = e.push(host, [way[0] * RAM_PUSH, 0.1, way[1] * RAM_PUSH]);
    sound(host, e, "minecraft:item.shield.block", 0.7);
}

/// Whether a body is met by one at `me` going `way`: before her, not behind.
fn meets(me: [[f64; 3]; 2], way: [f64; 2], b: [[f64; 3]; 2]) -> bool {
    let ahead = [way[0] * RAM_REACH, 0.0, way[1] * RAM_REACH];
    let near = (0..3).all(|i| {
        let (low, high) = (me[0][i] + ahead[i].min(0.0), me[1][i] + ahead[i].max(0.0));
        b[0][i] <= high + 0.3 && b[1][i] >= low - 0.3
    });
    let off = [0, 2].map(|i| (b[0][i] + b[1][i] - me[0][i] - me[1][i]) / 2.0);
    near && off[0] * way[0] + off[1] * way[1] > -0.3
}

/// Neither her own dolls, her own tamed animals nor armour stands.
fn spared(host: &dyn ServerHost, e: EntityRef, player: u128) -> bool {
    let Some(living) = host.living(e) else { return true };
    if e.kind(host).is_none_or(|k| k.id(host) == "minecraft:armor_stand") || living.owner(host) == Some(player) {
        return true;
    }
    e.tags(host).unwrap_or_default().iter().any(|t| t.strip_prefix("alice_dolls.of.").and_then(|o| u128::from_str_radix(o, 16).ok()) == Some(player))
}

/// Each tick with the shield up.
pub fn ramming(host: &mut dyn ServerHost, p: PlayerRef, tick: u64) {
    let e = p.entity();
    let id = e.id() as i32;
    let Some(way) = RAMS.lock().ok().and_then(|r| r.get(&id).filter(|r| tick < r.since + RAM_TICKS).map(|r| r.way)) else { return };
    let (Some(me), Some(level)) = (e.bounding_box(host), e.level(host)) else { return };
    let near = level.entities_in(host, me[0].map(|v| v - 2.0), me[1].map(|v| v + 2.0)).unwrap_or_default();
    let slow = host.effect_key("minecraft:slowness");
    for f in near {
        if f.id() == e.id() || spared(host, f, p.uuid()) || !f.bounding_box(host).is_some_and(|b| meets(me, way, b)) {
            continue;
        }
        if !RAMS.lock().is_ok_and(|mut r| r.get_mut(&id).is_some_and(|r| r.hit.insert(f.id()))) {
            continue;
        }
        BASHING.store(true, Relaxed);
        let hurt = f.hurt(host, "minecraft:player_attack", RAM_DAMAGE, Some(e), Some(e));
        BASHING.store(false, Relaxed);
        if hurt == Some(true) {
            let _ = f.push(host, [way[0] * RAM_THROW[0], RAM_THROW[1], way[1] * RAM_THROW[0]]);
            if let (Some(l), Some(key)) = (host.living(f), slow) {
                l.add_effect(host, &ActiveEffect::new(key, 40, 1, false, true, true));
            }
            sound(host, f, "minecraft:entity.player.attack.knockback", 0.8);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    static TURN: Mutex<()> = Mutex::new(());

    #[test]
    fn a_ram_meets_what_is_before_her() {
        let me = [[-0.3, 0.0, -0.3], [0.3, 1.8, 0.3]];
        let body = |x: f64, y: f64, z: f64| [[x - 0.3, y, z - 0.3], [x + 0.3, y + 1.8, z + 0.3]];
        let way = [0.0, 1.0];
        assert!(meets(me, way, body(0.0, 0.0, 1.5)));
        assert!(!meets(me, way, body(0.0, 0.0, -1.0)), "behind her");
        assert!(!meets(me, way, body(2.0, 0.0, 1.0)), "beside her");
        assert!(!meets(me, way, body(0.0, 3.0, 1.0)), "above her");
    }

    #[test]
    fn only_her_shield_weighs_nothing() {
        set_strides(77, true);
        assert!({ replays(Some((77, OFFHAND))); light() });
        assert!(!light(), "it is asked once");
        assert!(!{ replays(Some((77, 2))); light() }, "what she eats still slows her");
        assert!(!{ replays(Some((78, OFFHAND))); light() });
        set_strides(77, false);
        assert!(!{ replays(Some((77, OFFHAND))); light() });
    }

    #[test]
    fn clicks_count_only_behind_the_shield_and_sneaking_rams() {
        let _turn = TURN.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        told(0);
        clicked();
        assert_eq!(clicks(Some(OFFHAND)), 0);
        assert!(!rams());
        told(1);
        clicked();
        assert_eq!(clicks(None), 0, "lowered: the game counts its own");
        clicked();
        assert_eq!(clicks(Some(OFFHAND)), 1);
        assert!(!rams() && !take_ram());
        assert!(!weightless(OFFHAND));
        sneaks(true);
        assert!(rams() && take_ram() && !take_ram());
        told(3);
        assert!(weightless(OFFHAND) && !weightless(0));
        sneaks(false);
        told(0);
    }
}
