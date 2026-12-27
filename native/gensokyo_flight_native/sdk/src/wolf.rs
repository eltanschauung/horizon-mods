//! Momiji's Wolf Shield as a real shield: while it is up she holds a Wolf Shield (a vanilla shield,
//! named and marked) in her offhand, and only while she raises it does it block everything. What
//! her offhand held goes to her first free inventory slot (her feet when there is none) and comes
//! back to the offhand when the shield goes down. A Wolf Shield found on anyone whose shield is
//! not up is taken away.

use std::collections::HashMap;
use std::sync::{LazyLock, Mutex};

use mod_api::{Compound, Hand, HostTransaction, Identifier, ItemPlace, ItemResource, ItemStack, ServerHost, Tag};

const MARK: &str = "gensokyo_flight_wolf_shield";
const SHIELD: &str = "minecraft:shield";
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
