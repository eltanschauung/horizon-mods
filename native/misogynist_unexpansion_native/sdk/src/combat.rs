//! Weapons, as this pack fights with them (with the old combat mod's attack speed):
//!
//! - A spear's jab (a left click) pushes nothing back; its charge (held, then run in) still does.
//!   Its stab plays as fast as a sword's swing (`mixins/spear_stab.rs`), and Lunge dashes at most
//!   once a second (`mixins/lunge_cooldown.rs`).
//! - On a spear, Sharpness, Smite and Bane of Arthropods add half the damage they would.
//! - A mace hits 1 harder, and its smash adds less for the height fallen, Density aside
//!   (`mixins/mace_fall.rs`).
//! - An axe reaches half a block less than a sword.
//!
//! The damage and knockback hooks see the level alone (no item names, no entities): the spears'
//! item keys are taken at registration, and who is charging one is noted each server tick.

use std::collections::HashSet;
use std::sync::{LazyLock, Mutex};

use mod_api::serde_json::{Value, json};
use mod_api::{Compound, ItemKey, ItemStack, Registrar, ServerHost, Tag};

pub const SPEARS: [&str; 7] = [
    "minecraft:wooden_spear",
    "minecraft:stone_spear",
    "minecraft:copper_spear",
    "minecraft:iron_spear",
    "minecraft:golden_spear",
    "minecraft:diamond_spear",
    "minecraft:netherite_spear",
];

pub const AXES: [&str; 7] = [
    "minecraft:wooden_axe",
    "minecraft:stone_axe",
    "minecraft:copper_axe",
    "minecraft:iron_axe",
    "minecraft:golden_axe",
    "minecraft:diamond_axe",
    "minecraft:netherite_axe",
];

/// How much less an axe reaches than a sword (3 blocks), in blocks.
pub const AXE_REACH: f64 = -0.5;
/// What a mace adds to its damage.
pub const MACE_DAMAGE: f64 = 1.0;
/// The share of the damage enchantments give a spear.
pub const SPEAR_ENCHANT_SHARE: f32 = 0.5;

/// What vanilla's `#minecraft:sensitive_to_smite` holds (the undead).
const UNDEAD: [&str; 17] = [
    "minecraft:skeleton",
    "minecraft:stray",
    "minecraft:wither_skeleton",
    "minecraft:skeleton_horse",
    "minecraft:bogged",
    "minecraft:parched",
    "minecraft:zombie_horse",
    "minecraft:camel_husk",
    "minecraft:zombie",
    "minecraft:zombie_villager",
    "minecraft:zombified_piglin",
    "minecraft:zoglin",
    "minecraft:drowned",
    "minecraft:husk",
    "minecraft:zombie_nautilus",
    "minecraft:wither",
    "minecraft:phantom",
];

/// What vanilla's `#minecraft:sensitive_to_bane_of_arthropods` holds.
const ARTHROPODS: [&str; 5] = ["minecraft:bee", "minecraft:endermite", "minecraft:silverfish", "minecraft:spider", "minecraft:cave_spider"];

static SPEAR_KEYS: Mutex<Vec<ItemKey>> = Mutex::new(Vec::new());
/// The entity ids of the players charging a spear (holding its use), as of the last tick.
static CHARGING: LazyLock<Mutex<HashSet<i32>>> = LazyLock::new(Default::default);

pub fn register(r: &mut dyn Registrar) {
    let keys: Vec<ItemKey> = SPEARS.iter().map(|id| r.item_key(id)).collect();
    if let Ok(mut k) = SPEAR_KEYS.lock() {
        *k = keys;
    }
}

pub fn is_spear(stack: Option<&ItemStack>) -> bool {
    stack.is_some_and(|s| SPEAR_KEYS.lock().is_ok_and(|k| k.contains(&s.item())))
}

/// Once a tick: which players are charging a spear (using the item in their hand).
pub fn server_tick(host: &mut dyn ServerHost) {
    let mut now = HashSet::new();
    for player in host.players().server_players() {
        let entity = player.entity();
        if let Some(living) = host.living(entity)
            && living.item_use_remaining(host).is_some_and(|t| t > 0)
        {
            now.insert(entity.id() as i32);
        }
    }
    if let Ok(mut c) = CHARGING.lock() {
        *c = now;
    }
}

/// Whether a push from `attacker`, a spear in their main hand, is a jab's (not a charge's).
pub fn jab_push(attacker: i32, main: Option<&ItemStack>) -> bool {
    is_spear(main) && !CHARGING.lock().is_ok_and(|c| c.contains(&attacker))
}

/// The weapon's enchantment levels, by id.
fn levels(stack: &ItemStack) -> Vec<(String, i32)> {
    let Some(c) = stack.components() else { return Vec::new() };
    let Some(Tag::Compound(e)) = c.as_nbt().get(&"minecraft:enchantments".into()) else { return Vec::new() };
    let map: &Compound = match e.get(&"levels".into()) {
        Some(Tag::Compound(l)) => l,
        _ => e,
    };
    map.iter()
        .filter_map(|(k, v)| {
            let level = match v {
                Tag::Int(n) => *n,
                Tag::Short(n) => i32::from(*n),
                Tag::Byte(n) => i32::from(*n),
                _ => return None,
            };
            Some((k.to_string_lossy(), level))
        })
        .collect()
}

/// What vanilla's damage enchantments add to a hit on `victim` (Sharpness, and Smite or Bane of
/// Arthropods on the mobs they are for).
pub fn enchant_bonus(levels: &[(String, i32)], victim: &str) -> f32 {
    let mut bonus = 0.0;
    for (id, level) in levels {
        let l = *level as f32;
        if *level <= 0 {
            continue;
        }
        bonus += match id.as_str() {
            "minecraft:sharpness" => 1.0 + 0.5 * (l - 1.0),
            "minecraft:smite" if UNDEAD.contains(&victim) => 2.5 * l,
            "minecraft:bane_of_arthropods" if ARTHROPODS.contains(&victim) => 2.5 * l,
            _ => 0.0,
        };
    }
    bonus
}

/// A spear's hit on `victim`: `damage` less the share of its enchantments' bonus it no longer gets.
pub fn spear_damage(weapon: &ItemStack, victim: &str, damage: f32) -> f32 {
    let bonus = enchant_bonus(&levels(weapon), victim);
    (damage - bonus * (1.0 - SPEAR_ENCHANT_SHARE)).max(0.0)
}

/// `amount` added to the `attribute_modifiers` entry for `attribute` with `id`, or a new entry.
fn add_modifier(components: &mut mod_api::serde_json::Map<String, Value>, attribute: &str, id: &str, amount: f64) {
    let entry = components.entry("minecraft:attribute_modifiers").or_insert_with(|| json!([]));
    // `items.json` writes the list itself; an older form wraps it in `modifiers`.
    let list = match entry {
        Value::Array(list) => list,
        Value::Object(o) => match o.entry("modifiers").or_insert_with(|| json!([])) {
            Value::Array(list) => list,
            _ => return,
        },
        _ => return,
    };
    if let Some(m) = list.iter_mut().find(|m| m.get("type").and_then(Value::as_str) == Some(attribute) && m.get("id").and_then(Value::as_str) == Some(id)) {
        let old = m.get("amount").and_then(Value::as_f64).unwrap_or(0.0);
        m["amount"] = json!(old + amount);
    } else {
        list.push(json!({"type": attribute, "id": id, "amount": amount, "operation": "add_value", "slot": "mainhand"}));
    }
}

/// The mace's damage and the axes' reach, in their default components.
pub fn modify_components(item: &str, components: &mut mod_api::serde_json::Map<String, Value>) {
    if item == "minecraft:mace" {
        add_modifier(components, "minecraft:attack_damage", "minecraft:base_attack_damage", MACE_DAMAGE);
    } else if AXES.contains(&item) {
        add_modifier(components, "minecraft:entity_interaction_range", "misogynist_unexpansion_native:axe_reach", AXE_REACH);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn l(pairs: &[(&str, i32)]) -> Vec<(String, i32)> {
        pairs.iter().map(|(k, v)| ((*k).to_owned(), *v)).collect()
    }

    #[test]
    fn damage_enchantments_add_what_vanilla_adds() {
        assert_eq!(enchant_bonus(&l(&[("minecraft:sharpness", 5)]), "minecraft:pig"), 3.0);
        assert_eq!(enchant_bonus(&l(&[("minecraft:smite", 5)]), "minecraft:zombie"), 12.5);
        assert_eq!(enchant_bonus(&l(&[("minecraft:smite", 5)]), "minecraft:pig"), 0.0);
        assert_eq!(enchant_bonus(&l(&[("minecraft:bane_of_arthropods", 2)]), "minecraft:spider"), 5.0);
        assert_eq!(enchant_bonus(&l(&[("minecraft:unbreaking", 3)]), "minecraft:zombie"), 0.0);
    }

    #[test]
    fn the_mace_hits_one_harder_and_axes_reach_less() {
        let mut c = json!({"minecraft:attribute_modifiers": [
            {"type": "minecraft:attack_damage", "id": "minecraft:base_attack_damage", "amount": 5.0, "operation": "add_value", "slot": "mainhand"}
        ]});
        modify_components("minecraft:mace", c.as_object_mut().unwrap());
        assert_eq!(c["minecraft:attribute_modifiers"][0]["amount"], json!(6.0));
        let mut a = json!({"minecraft:attribute_modifiers": []});
        modify_components("minecraft:iron_axe", a.as_object_mut().unwrap());
        assert_eq!(a["minecraft:attribute_modifiers"][0]["type"], json!("minecraft:entity_interaction_range"));
        assert_eq!(a["minecraft:attribute_modifiers"][0]["amount"], json!(AXE_REACH));
        let mut s = json!({});
        modify_components("minecraft:iron_sword", s.as_object_mut().unwrap());
        assert_eq!(s, json!({}));
    }
}
