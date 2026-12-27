//! The Kappa Terminal's own power and tools: an energy store that pipes fill, a charge slot, an
//! energy furnace (dear, but far faster than any furnace) and an anvil that runs on power instead
//! of levels. Without power the terminal neither hands out items nor crafts.

use std::collections::{BTreeMap, HashMap};
use std::sync::{LazyLock, Mutex};

use mod_api::{Compound, Host, ItemResource, ItemStack, ModEnergyBuffer, ServerHost, Tag};

/// The most the terminal holds, and what it takes in a tick (a Giga Kappa Cell's rate).
pub const CAPACITY: u32 = 1_000_000;
pub const TAKE_IN: u32 = 102_400;
/// What a stack taken from the network costs, and a craft from the grid.
pub const TAKE_FE: u32 = 20;
pub const CRAFT_FE: u32 = 40;
/// The charge slot's rate.
pub const CHARGE_RATE: u32 = 20_000;
/// The energy furnace: each item costs as much as 25 vanilla furnace smelts' worth of coal in
/// Mekanism's terms, and it does several a tick (a furnace does one in ten seconds).
pub const SMELT_FE: u32 = 5_000;
pub const SMELT_PER_TICK: u32 = 4;
/// The anvil: a flat cost for each job, and more for each level vanilla would have asked.
pub const ANVIL_FE: u32 = 10_000;
pub const ANVIL_FE_PER_LEVEL: u32 = 5_000;

/// The terminal's slots after the crafting grid (0 to 8) and its result (9).
pub const RESULT: usize = 9;
pub const CHARGE: usize = 10;
pub const SMELT_IN: usize = 11;
pub const SMELT_OUT: usize = 12;
pub const ANVIL_LEFT: usize = 13;
pub const ANVIL_RIGHT: usize = 14;
pub const ANVIL_OUT: usize = 15;
pub const SLOTS: usize = 16;

const ENERGY: &str = "energy";

pub fn buffer() -> ModEnergyBuffer {
    ModEnergyBuffer {
        capacity: CAPACITY as i32,
        max_insert: TAKE_IN as i32,
        max_extract: 0,
        insert_faces: [true; 6],
        extract_faces: [false; 6],
    }
}

/// Power spent away from the terminal's own tick (takes and crafts), by its place: taken from it on
/// its next tick.
static SPENT: LazyLock<Mutex<HashMap<[i32; 3], u32>>> = LazyLock::new(Default::default);

pub fn spend(pos: [i32; 3], fe: u32) {
    if let Ok(mut s) = SPENT.lock() {
        let e = s.entry(pos).or_default();
        *e = e.saturating_add(fe);
    }
}

fn spent(pos: [i32; 3]) -> u32 {
    SPENT.lock().ok().and_then(|mut s| s.remove(&pos)).unwrap_or(0)
}

/// What the terminal at `pos` in `level` holds, less what is waiting to be taken from it.
pub fn energy_at(host: &dyn ServerHost, level: mod_api::LevelRef, pos: [i32; 3]) -> u32 {
    let held = host.block_entity(level, pos).and_then(|e| e.data(host)).map_or(0, |d| crate::cell::energy_in(&d));
    let owed = SPENT.lock().ok().and_then(|s| s.get(&pos).copied()).unwrap_or(0);
    held.min(CAPACITY).saturating_sub(owed)
}

/// One tick of the terminal at `pos`: its power taken for what was spent, the crafting result
/// hidden while it has none, then the charge slot, the furnace and the anvil, each while the
/// power lasts. Whether anything changed.
pub fn tick(host: &mut dyn ServerHost, pos: [i32; 3], nbt: &mut Compound, items: &mut Vec<Option<ItemStack>>) -> bool {
    if items.len() < SLOTS {
        items.resize(SLOTS, None);
    }
    let before = crate::cell::energy_in(nbt).min(CAPACITY);
    let mut energy = before.saturating_sub(spent(pos));
    let mut changed = false;
    if energy < CRAFT_FE && items[RESULT].is_some() {
        items[RESULT] = None;
        changed = true;
    }
    if let Some(stack) = items[CHARGE].clone()
        && energy > 0
        && let Some((put, back)) = crate::screens::charge(host, &stack, energy.min(CHARGE_RATE))
    {
        items[CHARGE] = back;
        energy -= put.min(energy);
        changed = true;
    }
    for _ in 0..SMELT_PER_TICK {
        if energy < SMELT_FE || !smelt_one(host, items) {
            break;
        }
        energy -= SMELT_FE;
        changed = true;
    }
    if items[ANVIL_OUT].is_none()
        && let (Some(left), Some(right)) = (items[ANVIL_LEFT].clone(), items[ANVIL_RIGHT].clone())
        && let Some(job) = anvil(host, &left, &right)
    {
        let cost = ANVIL_FE + ANVIL_FE_PER_LEVEL * job.levels;
        if energy >= cost {
            items[ANVIL_OUT] = Some(job.result);
            items[ANVIL_LEFT] = left.shrink(1);
            items[ANVIL_RIGHT] = right.shrink(job.right_used);
            energy -= cost;
            changed = true;
        }
    }
    if energy != before {
        nbt.insert(ENERGY.into(), Tag::Int(energy as i32));
        changed = true;
    }
    changed
}

/// Smelts one item from the furnace's input into its output: false when there is nothing to
/// smelt or no room.
fn smelt_one(host: &mut dyn ServerHost, items: &mut [Option<ItemStack>]) -> bool {
    let Some(input) = items[SMELT_IN].clone() else { return false };
    let Ok(smelting) = mod_api::Identifier::parse("minecraft:smelting") else { return false };
    let Some(level) = host.levels().list_levels().into_iter().next() else { return false };
    let mut one = input.clone();
    if one.set_count(1).is_err() {
        return false;
    }
    let Ok(Some(found)) = level.recipe_for(host, &smelting, &mod_api::RecipeInput::Single(one)) else { return false };
    let made = found.output;
    let out = match items[SMELT_OUT].clone() {
        None => made,
        Some(mut have) => {
            let max = host.max_stack_size(have.item()).unwrap_or(64);
            if !have.is_stackable_with(&made) || have.count() + made.count() > max || have.grow(made.count()).is_err() {
                return false;
            }
            have
        }
    };
    items[SMELT_OUT] = Some(out);
    items[SMELT_IN] = input.shrink(1);
    true
}

// ---- The anvil ----

/// An anvil job: what it makes, how many of the right-hand stack it uses, and the levels vanilla
/// would have asked (each costs power here).
#[derive(Debug, Clone)]
pub struct AnvilJob {
    pub result: ItemStack,
    pub right_used: u32,
    pub levels: u32,
}

const BOOK: &str = "minecraft:enchanted_book";
const ENCHANTS: &str = "minecraft:enchantments";
const STORED: &str = "minecraft:stored_enchantments";

/// What vanilla's anvil makes of `left` and `right`, without renaming and without the levels that
/// grow with each use: an enchanted book's enchantments put on, two of an item joined (durability
/// added, with vanilla's 12% more, and enchantments merged), or a damaged item mended with its
/// repair material (a quarter of its durability each).
pub fn anvil(host: &dyn Host, left: &ItemStack, right: &ItemStack) -> Option<AnvilJob> {
    let left_id = left.item().id(host);
    let right_id = right.item().id(host);
    let l = ItemResource::of(left);
    let r = ItemResource::of(right);
    let left_book = left_id == BOOK;
    let damageable = l.damageable(host);
    let max = host.max_damage(left.item()).unwrap_or(0);
    // A repair material: as many as it takes, a quarter of its durability each.
    if damageable && left.is_damaged() && max > 0 && left_id != right_id && l.repairable(host, &r) {
        let quarter = (max / 4).max(1);
        let mut damage = left.damage();
        let mut used = 0;
        while damage > 0 && used < right.count() {
            damage = damage.saturating_sub(quarter);
            used += 1;
        }
        let mut result = one_of(left)?;
        result.set_damage(damage);
        return Some(AnvilJob { result, right_used: used, levels: used });
    }
    let same = left_id == right_id;
    if !same && right_id != BOOK {
        return None;
    }
    let field = if left_book { STORED } else { ENCHANTS };
    let mut levels = enchantments(host, &l, field);
    let adding = enchantments(host, &r, if right_id == BOOK { STORED } else { ENCHANTS });
    let mut cost = 0u32;
    let mut enchanted = false;
    for (id, &lvl) in &adding {
        if !left_book && !supports(host, &left_id, id) {
            continue;
        }
        if levels.keys().any(|have| have != id && !host.enchantments_compatible(have, id)) {
            continue;
        }
        let now = match levels.get(id) {
            Some(&have) if have == lvl => (lvl + 1).min(max_level(id).unwrap_or(lvl)),
            Some(&have) => have.max(lvl),
            None => lvl,
        };
        if levels.get(id) != Some(&now) {
            levels.insert(id.clone(), now);
            cost += now;
            enchanted = true;
        }
    }
    let mut result = one_of(left)?;
    let mut repaired = false;
    if same && damageable && left.is_damaged() && max > 0 {
        let left_dur = max - left.damage().min(max);
        let right_dur = max - right.damage().min(max);
        let durability = (left_dur + right_dur + max * 12 / 100).min(max);
        result.set_damage(max - durability);
        repaired = true;
        cost += 2;
    }
    if !enchanted && !repaired {
        return None;
    }
    if enchanted {
        result = with_enchantments(host, &result, field, &levels)?;
    }
    Some(AnvilJob { result, right_used: 1, levels: cost.max(1) })
}

fn one_of(stack: &ItemStack) -> Option<ItemStack> {
    let mut one = stack.clone();
    one.set_count(1).ok()?;
    Some(one)
}

/// The enchantment levels in component `field`, kept either as vanilla's full form (`levels`) or
/// as the bare map.
fn enchantments(host: &dyn Host, item: &ItemResource, field: &str) -> BTreeMap<String, u32> {
    let id = mod_api::ComponentId::new(field);
    let Some(Tag::Compound(c)) = id.and_then(|id| item.value(host, &id)) else { return BTreeMap::new() };
    let map = match c.get(&"levels".into()) {
        Some(Tag::Compound(levels)) => levels.clone(),
        _ => c,
    };
    map.iter()
        .filter_map(|(k, v)| {
            let n = match v {
                Tag::Int(n) => *n,
                Tag::Short(n) => i32::from(*n),
                Tag::Byte(n) => i32::from(*n),
                _ => return None,
            };
            (n > 0).then(|| (k.to_string_lossy(), n as u32))
        })
        .collect()
}

fn with_enchantments(host: &dyn Host, stack: &ItemStack, field: &str, levels: &BTreeMap<String, u32>) -> Option<ItemStack> {
    let mut map = Compound::new();
    for (id, lvl) in levels {
        map.insert(id.as_str().into(), Tag::Int(*lvl as i32));
    }
    let id = mod_api::ComponentId::new(field)?;
    ItemResource::of(stack).with_component(host, &id, Tag::Compound(map)).ok()?.to_stack(1)
}

/// Whether enchantment `id` goes on `item`, by vanilla's `enchantable` item tags; another mod's
/// enchantment goes on anything enchantable.
fn supports(host: &dyn Host, item: &str, id: &str) -> bool {
    let Some(tag) = supported_tag(id) else { return true };
    let (Ok(registry), Ok(entry)) = (mod_api::Identifier::parse("minecraft:item"), mod_api::Identifier::parse(item)) else {
        return false;
    };
    host.registry_entry_in_tag(&mod_api::RegistryEntry::new(registry, entry), tag).unwrap_or(false)
}

/// The item tag a vanilla enchantment's `supported_items` names.
pub fn supported_tag(id: &str) -> Option<&'static str> {
    Some(match id.strip_prefix("minecraft:")? {
        "protection" | "fire_protection" | "blast_protection" | "projectile_protection" | "thorns" => "minecraft:enchantable/armor",
        "feather_falling" | "depth_strider" | "frost_walker" | "soul_speed" => "minecraft:enchantable/foot_armor",
        "respiration" | "aqua_affinity" => "minecraft:enchantable/head_armor",
        "swift_sneak" => "minecraft:enchantable/leg_armor",
        "sharpness" | "smite" | "bane_of_arthropods" => "minecraft:enchantable/sharp_weapon",
        "knockback" | "looting" | "sweeping_edge" => "minecraft:enchantable/sword",
        "fire_aspect" => "minecraft:enchantable/fire_aspect",
        "efficiency" => "minecraft:enchantable/mining",
        "silk_touch" | "fortune" => "minecraft:enchantable/mining_loot",
        "unbreaking" | "mending" => "minecraft:enchantable/durability",
        "power" | "punch" | "flame" | "infinity" => "minecraft:enchantable/bow",
        "multishot" | "piercing" | "quick_charge" => "minecraft:enchantable/crossbow",
        "loyalty" | "riptide" | "channeling" | "impaling" => "minecraft:enchantable/trident",
        "luck_of_the_sea" | "lure" => "minecraft:enchantable/fishing",
        "density" | "breach" | "wind_burst" => "minecraft:enchantable/mace",
        "binding_curse" => "minecraft:enchantable/equippable",
        "vanishing_curse" => "minecraft:enchantable/vanishing",
        _ => return None,
    })
}

/// A vanilla enchantment's highest level; None for another mod's (its levels only ever take the
/// higher of the two then, never one more).
pub fn max_level(id: &str) -> Option<u32> {
    Some(match id.strip_prefix("minecraft:")? {
        "sharpness" | "smite" | "bane_of_arthropods" | "efficiency" | "impaling" | "density" | "power" => 5,
        "protection" | "fire_protection" | "blast_protection" | "projectile_protection" | "feather_falling" | "piercing"
        | "breach" => 4,
        "unbreaking" | "fortune" | "looting" | "respiration" | "thorns" | "depth_strider" | "sweeping_edge" | "lure"
        | "luck_of_the_sea" | "loyalty" | "riptide" | "quick_charge" | "soul_speed" | "swift_sneak" | "wind_burst" => 3,
        "knockback" | "fire_aspect" | "punch" | "frost_walker" => 2,
        _ => 1,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn vanilla_levels_and_tags_read_right() {
        assert_eq!(max_level("minecraft:sharpness"), Some(5));
        assert_eq!(max_level("minecraft:power"), Some(5));
        assert_eq!(max_level("minecraft:protection"), Some(4));
        assert_eq!(max_level("minecraft:piercing"), Some(4));
        assert_eq!(max_level("minecraft:mending"), Some(1));
        assert_eq!(max_level("minecraft:unbreaking"), Some(3));
        assert_eq!(max_level("othermod:zap"), None);
        assert_eq!(supported_tag("minecraft:efficiency"), Some("minecraft:enchantable/mining"));
        assert_eq!(supported_tag("othermod:zap"), None);
    }

    #[test]
    fn the_slots_follow_the_grid() {
        assert_eq!((RESULT, CHARGE, ANVIL_OUT, SLOTS), (9, 10, 15, 16));
        assert!(SMELT_FE * SMELT_PER_TICK <= TAKE_IN);
    }
}
