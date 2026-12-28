//! Every Kappa block drops itself when it breaks, whatever breaks it. Its loot table should
//! already drop it; when that drop is missing (another mod's change, or anything else that leaves
//! it out), it is put back here. The blocks that drop themselves from the code instead (the cells
//! and the Fairy Jar, with what they hold, and the Kappa Server, whose top drops nothing) are left
//! to it.

use std::collections::HashMap;
use std::sync::{LazyLock, Mutex};

use mod_api::{ItemDrop, ItemKey, ItemStack, ServerHost};

/// The blocks whose own drop the code makes.
pub const DROPPED_BY_CODE: [&str; 8] = [
    crate::machines::CELL,
    crate::machines::UPGRADED_CELL,
    crate::machines::GIGA_CELL,
    crate::machines::CREATIVE_CELL,
    crate::machines::INFINITE_CELL,
    crate::jars::JAR_BLOCK,
    crate::server::SERVER,
    crate::server::UPPER,
];

/// Each Kappa block's item, learned once the game is up.
static ITEMS: LazyLock<Mutex<HashMap<String, ItemKey>>> = LazyLock::new(Default::default);

/// Learns the items of the Kappa blocks (every item of the mod that is also a block), once.
pub fn learn(host: &dyn ServerHost) {
    let Ok(mut items) = ITEMS.lock() else { return };
    if !items.is_empty() {
        return;
    }
    for id in crate::TOOLTIP_ITEMS.iter().copied().chain([crate::terminal::TERMINAL, crate::terminal::CABLE]) {
        if DROPPED_BY_CODE.contains(&id) || host.block_state_id(id).is_none() {
            continue;
        }
        if let Some(key) = mod_api::Identifier::parse(id).ok().and_then(|i| host.item_key(&i)) {
            items.insert(id.to_owned(), key);
        }
    }
}

/// A block broke with `drops`: a Kappa block missing its own item gets it back.
pub fn block_drops(level: &dyn mod_api::LevelHost, event: &mut mod_api::BlockDropsEvent<'_>) {
    if event.cancelled {
        return;
    }
    let Some(block) = level.state_block(event.state) else { return };
    if !block.starts_with("kappa_tech:") || DROPPED_BY_CODE.contains(&block) {
        return;
    }
    let Some(key) = ITEMS.lock().ok().and_then(|i| i.get(block).copied()) else { return };
    if event.drops.iter().any(|d| d.stack.item() == key) {
        return;
    }
    let Some(stack) = ItemStack::new(key, 1) else { return };
    let p = event.pos;
    let at = [f64::from(p.x) + 0.5, f64::from(p.y) + 0.5, f64::from(p.z) + 0.5];
    event.drops.push(ItemDrop::new(stack, at, [0.0, 0.1, 0.0], 10));
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every Kappa block has a loot table that drops itself, or its drop is the code's.
    #[test]
    fn every_block_drops_itself() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let blocks = root.join("data/kappa_tech/horizon/block");
        let Ok(dir) = std::fs::read_dir(&blocks) else { return };
        let mut checked = 0;
        for entry in dir.flatten() {
            let name = entry.file_name().to_string_lossy().trim_end_matches(".json").to_owned();
            let id = format!("kappa_tech:{name}");
            if DROPPED_BY_CODE.contains(&id.as_str()) {
                continue;
            }
            // A double chest drops two single ones, from its left block.
            if let Some((tier, part)) = crate::chests::part_of(&id)
                && part != crate::chests::Part::Single
            {
                let loot = std::fs::read_to_string(root.join(format!("data/kappa_tech/loot_table/blocks/{name}.json"))).unwrap_or_default();
                let two = loot.contains(&format!("\"{}\"", tier.block())) && loot.contains("\"rolls\": 2");
                assert_eq!(two, part == crate::chests::Part::Left, "{id}");
                continue;
            }
            let loot = root.join(format!("data/kappa_tech/loot_table/blocks/{name}.json"));
            let text = std::fs::read_to_string(&loot).unwrap_or_default();
            assert!(text.contains(&format!("\"{id}\"")), "{id} has no loot table dropping itself");
            checked += 1;
        }
        assert!(checked == 0 || checked > 10);
    }
}
