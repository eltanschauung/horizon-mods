//! The vault's chests and their loot: Vault Hunters 3's wooden, gilded, living and ornate chests
//! with the loot its tables give that this game has (`loot.txt`, from its `*_chest_raw` tables;
//! its own items are left out). A chest is filled when first opened, or spills when broken
//! unopened, always the same for the same chest. One in twenty is a trap.

use std::sync::LazyLock;

use mod_api::{
    ActiveEffect, BlockClick, BlockEntityPart, BlockPart, BlockUpdateFlags, Compound, HostTransaction, ITEMS, ItemResource,
    ItemStack, LevelRef, LivingRef, ModContainer, Screen, ScreenEvent, ServerHost, Tag,
};

use super::rooms::{mix, mix_at};
use super::{find, in_vault};

pub const CHESTS: [&str; 4] = [
    "kappa_tech:wooden_vault_chest",
    "kappa_tech:gilded_vault_chest",
    "kappa_tech:living_vault_chest",
    "kappa_tech:ornate_vault_chest",
];
pub const CRATE: &str = "kappa_tech:vault_crate";
const SLOTS: usize = 27;

struct Table {
    least: u32,
    most: u32,
    /// Item, least, most, weight.
    entries: Vec<(&'static str, u32, u32, u32)>,
}

/// The four chests' tables, as [`CHESTS`].
static TABLES: LazyLock<Vec<Table>> = LazyLock::new(|| {
    let mut out: Vec<Table> = Vec::new();
    for line in include!("loot.data.rs").lines() {
        let f: Vec<&str> = line.split('\t').collect();
        let n = |i: usize| f.get(i).and_then(|v| v.parse().ok()).unwrap_or(1);
        if f[0] == "#" {
            out.push(Table { least: n(2), most: n(3), entries: Vec::new() });
        } else if let Some(t) = out.last_mut() {
            t.entries.push((f[0], n(1), n(2), n(3)));
        }
    }
    out
});

/// What chest `kind` holds for the roll `seed`: half as many rolls again with `bonus`.
fn roll(kind: usize, seed: u64, bonus: bool) -> Vec<(&'static str, u32)> {
    let Some(table) = TABLES.get(kind) else { return Vec::new() };
    let rolls = table.least + (mix(seed, 1) % u64::from(table.most - table.least + 1)) as u32;
    let rolls = if bonus { rolls * 3 / 2 } else { rolls };
    let total: u32 = table.entries.iter().map(|e| e.3).sum();
    (0..u64::from(rolls))
        .filter_map(|i| {
            let roll = mix(seed, 100 + i);
            let mut at = (roll % u64::from(total.max(1))) as u32;
            let e = table.entries.iter().find(|e| {
                let here = at < e.3;
                at = at.saturating_sub(e.3);
                here
            })?;
            Some((e.0, e.1 + (mix(roll, 1) % u64::from(e.2 - e.1 + 1)) as u32))
        })
        .collect()
}

/// The guardian's crate: an ornate and a gilded chest's worth for each winner, with diamonds,
/// emeralds and experience, and sometimes the next vault's rock.
fn crate_loot(seed: u64, power: u32, bonus: bool, winners: usize) -> Vec<(&'static str, u32)> {
    let mut out = Vec::new();
    for w in 0..winners.clamp(1, 4) as u64 {
        for (i, kind) in [3, 1].into_iter().enumerate() {
            out.extend(roll(kind, mix(seed, w * 10 + i as u64), bonus));
        }
        let more = power.min(30) / 10;
        let n = |salt, most: u64| (mix(seed, w * 10 + salt) % most) as u32;
        out.push(("minecraft:diamond", 3 + more + n(5, 4)));
        out.push(("minecraft:emerald", 4 + more + n(6, 8)));
        out.push(("minecraft:experience_bottle", 8 + n(7, 9)));
        if n(8, 3) == 0 {
            out.push((super::ROCK, 1));
        }
    }
    out
}

/// What an enchanted book can hold, and how strong.
const BOOKS: [(&str, i32); 16] = [
    ("sharpness", 5),
    ("protection", 4),
    ("efficiency", 5),
    ("unbreaking", 3),
    ("fortune", 3),
    ("looting", 3),
    ("power", 5),
    ("feather_falling", 4),
    ("respiration", 3),
    ("fire_aspect", 2),
    ("silk_touch", 1),
    ("infinity", 1),
    ("depth_strider", 3),
    ("thorns", 3),
    ("sweeping_edge", 3),
    ("mending", 1),
];

fn stacks(host: &dyn ServerHost, loot: Vec<(&str, u32)>, seed: u64) -> Vec<ItemStack> {
    let mut out = Vec::new();
    for (i, (item, count)) in loot.into_iter().enumerate() {
        let Some(mut stack) = crate::stack_of(host, item) else { continue };
        if item == "minecraft:enchanted_book" {
            let roll = mix(seed, 900 + i as u64);
            let (name, most) = BOOKS[(roll % BOOKS.len() as u64) as usize];
            let level = 1 + (mix(roll, 1) % most as u64) as i32;
            let mut held = Compound::new();
            held.insert(format!("minecraft:{name}").as_str().into(), Tag::Int(level));
            let mut patch = Compound::new();
            patch.insert("minecraft:stored_enchantments".into(), Tag::Compound(held));
            if stack.apply_components(&patch).is_err() {
                continue;
            }
        }
        // What doesn't stack so high comes as several.
        if stack.set_count(count).is_ok() {
            out.push(stack);
        } else {
            out.extend((0..count).filter_map(|_| crate::stack_of(host, item)));
        }
    }
    out
}

pub fn container(block: &str) -> ModContainer {
    let all: Vec<usize> = (0..SLOTS).collect();
    ModContainer { facing: None,
        slots: SLOTS,
        faces: std::array::from_fn(|_| all.clone()),
        inputs: all.clone(),
        outputs: all,
        menu: Some(block.to_owned()),
    }
}

pub struct ChestPart;

#[mod_api::horizon_part]
impl BlockPart for ChestPart {}

#[mod_api::horizon_part]
impl BlockEntityPart for ChestPart {
    fn screen(&self, _: &dyn mod_api::Host, event: &mut ScreenEvent<'_>) -> Option<Screen> {
        (CHESTS.contains(&event.block) || event.block == CRATE).then(|| Screen { armor_x: 0., armor_y: 0., offhand_x: 0., offhand_y: 0.,
            width: 176.0,
            height: 168.0,
            slots: (0..SLOTS).map(|i| Some(mod_api::ScreenSlot { position: [8.0 + 18.0 * (i % 9) as f32, 18.0 + 18.0 * (i / 9) as f32], no_item_icon: None })).collect(),
            inventory_y: 86.0,
            inventory_x: 8.0,
            own_labels: false,
            own_background: false,
            recipe_book: None,
            recipe_book_toggle: None,
        })
    }
}

/// A chest's own number: the same whenever it is asked.
fn seed(level: LevelRef, pos: [i32; 3]) -> u64 {
    mix_at(level.dimension_id().bytes().fold(7, |h, b| mix(h, u64::from(b))), pos)
}

/// Sets `state` at `pos` and makes sure it has its slots: a generated chest has none until then.
fn set_with_slots(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], state: &str) -> bool {
    let flags = BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS;
    let Some(state) = host.block_state_id(state) else { return false };
    let _ = level.set_block(host, pos, state, flags);
    if level.capability(host, &ITEMS, pos, None).is_some() {
        return true;
    }
    if let Some(air) = host.block_state_id("minecraft:air") {
        let _ = level.set_block(host, pos, air, flags);
    }
    let _ = level.set_block(host, pos, state, flags);
    level.capability(host, &ITEMS, pos, None).is_some()
}

/// Puts `stacks` in the slots at `pos`, spread about; what doesn't fit drops on top.
fn fill(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], stacks: Vec<ItemStack>, seed: u64) {
    let Some(slots) = level.capability(host, &ITEMS, pos, None) else {
        stacks.into_iter().for_each(|s| crate::drop_stack(host, level, pos, s));
        return;
    };
    let size = slots.size(host).max(1);
    for (i, stack) in stacks.into_iter().enumerate() {
        let resource = ItemResource::of(&stack);
        let count = stack.count();
        let slot = (mix(seed, 500 + i as u64) % size as u64) as usize;
        let mut went = 0;
        if slots.amount(host, slot) == 0 {
            went = host.transaction(|host, tx| Ok::<_, ()>(slots.insert(host, tx, slot, &resource, count))).unwrap_or(0);
        }
        if went < count {
            went += host.transaction(|host, tx| Ok::<_, ()>(slots.insert_any(host, tx, &resource, count - went))).unwrap_or(0);
        }
        if let Some(left) = resource.to_stack(count.saturating_sub(went)) {
            crate::drop_stack(host, level, pos, left);
        }
    }
}

fn bonus(host: &dyn ServerHost, level: LevelRef) -> bool {
    find(host, level.dimension_id()).is_some_and(|r| r.modifiers.contains(&super::Modifier::Plentiful))
}

pub fn click_block(host: &mut dyn ServerHost, click: &BlockClick<'_>) -> Option<()> {
    let player = host.player(click.player)?;
    let level = player.level(host)?;
    let block = crate::block_at(host, level, click.pos)?;
    let kind = CHESTS.iter().position(|c| *c == block);
    if kind.is_none() && block != CRATE {
        return None;
    }
    if player.is_secondary_use_active(host) == Some(true) && click.stack.is_some() {
        return None;
    }
    if !crate::fresh_click(click.player) {
        return Some(());
    }
    let pos = click.pos;
    if let Some(kind) = kind
        && level.block_property(host, pos, "opened").as_deref() != Some("true")
    {
        let facing = level.block_property(host, pos, "facing").unwrap_or_else(|| "north".into());
        if !set_with_slots(host, level, pos, &format!("{block}[facing={facing},opened=true]")) {
            return Some(());
        }
        if in_vault(level.dimension_id()) {
            let seed = seed(level, pos);
            let plentiful = bonus(host, level);
            let loot = stacks(host, roll(kind, seed, plentiful), seed);
            fill(host, level, pos, loot, seed);
            if mix(seed, 3) % 20 == 0 {
                trap(host, level, pos, player, mix(seed, 4));
            }
        }
        crate::sound(host, level, pos, "minecraft:block.chest.open", 0.6, 0.9);
    }
    let entity = host.block_entity(level, pos)?;
    let _ = player.open_menu(host, entity);
    Some(())
}

/// A trapped chest: mobs, or a moment's poison or blindness.
fn trap(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], player: mod_api::PlayerRef, roll: u64) {
    crate::action_bar(host, player.uuid(), "§cIt was a trap!");
    crate::sound(host, level, pos, "minecraft:entity.evoker.prepare_summon", 0.8, 1.2);
    let effect = match roll % 4 {
        0 => "minecraft:poison",
        1 => "minecraft:blindness",
        _ => {
            if let Some(at) = player.entity().position(host) {
                super::ambush(host, level, at);
            }
            return;
        }
    };
    if let Some(key) = host.effect_key(effect) {
        LivingRef::new(player.entity()).add_effect(host, &ActiveEffect::new(key, 100, 0, false, true, true));
    }
}

/// The guardian's crate set down at `pos` with its loot.
pub fn put_crate(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], power: u32, bonus: bool, winners: usize) {
    let seed = mix(seed(level, pos), super::now());
    let loot = stacks(host, crate_loot(seed, power, bonus, winners), seed);
    // Where it can't stand, its loot drops instead.
    let _ = set_with_slots(host, level, pos, CRATE);
    fill(host, level, pos, loot, seed);
}

/// A vault's chest broken unopened spills what it would have held.
pub fn broken(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], block: &str) {
    let Some(kind) = CHESTS.iter().position(|c| *c == block) else { return };
    if !in_vault(level.dimension_id()) || level.block_property(host, pos, "opened").as_deref() == Some("true") {
        return;
    }
    let seed = seed(level, pos);
    let plentiful = bonus(host, level);
    for stack in stacks(host, roll(kind, seed, plentiful), seed) {
        crate::drop_stack(host, level, pos, stack);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_chest_has_its_table() {
        assert_eq!(TABLES.len(), CHESTS.len());
        for t in TABLES.iter() {
            assert!(t.least >= 4 && t.most >= t.least && t.entries.len() > 10);
            assert!(t.entries.iter().all(|e| e.0.starts_with("minecraft:") && e.1 >= 1 && e.2 >= e.1 && e.3 >= 1));
        }
    }

    #[test]
    fn a_chest_holds_the_same_each_time_and_fits() {
        for kind in 0..4 {
            for i in 0..200 {
                let s = mix(3, i);
                let held = roll(kind, s, false);
                assert_eq!(held, roll(kind, s, false));
                assert!(held.len() >= TABLES[kind].least as usize && held.len() <= SLOTS);
                assert!(roll(kind, s, true).len() >= held.len());
            }
        }
    }

    #[test]
    fn the_crate_always_pays() {
        for i in 0..50 {
            let c = crate_loot(mix(8, i), 0, false, 1);
            assert!(c.iter().any(|(i, n)| *i == "minecraft:diamond" && *n >= 3));
            assert!(c.len() <= SLOTS, "{}", c.len());
        }
    }

    #[test]
    fn books_have_real_levels() {
        assert!(BOOKS.iter().all(|(_, most)| (1..=5).contains(most)));
    }
}
