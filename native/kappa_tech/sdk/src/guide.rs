//! The Kappa Guide: crafted (and listed in JEI) as its own item, which opens the guide book's
//! screen on the client (`guide_book.rs`) when used.
//!
//! Until 0.19.0 it became a written book in its owner's inventory. Those books, told apart by the
//! guide's item model, turn back into the guide.

use mod_api::{ServerHost, Tag};

pub const GUIDE: &str = "kappa_tech:kappa_guide";

/// Whether `stack` is one of the written books the guide used to become.
fn old_book(host: &dyn ServerHost, stack: &mod_api::ItemStack) -> bool {
    stack.item().id(host) == "minecraft:written_book"
        && stack
            .components()
            .and_then(|c| c.as_nbt().get(&"minecraft:item_model".into()).cloned())
            .is_some_and(|t| matches!(t, Tag::String(s) if s.to_string_lossy() == GUIDE))
}

/// Every 10 ticks: each old guide book in a player's inventory becomes the guide again.
pub fn tick(host: &mut dyn ServerHost) {
    let Some(key) = mod_api::Identifier::parse(GUIDE).ok().and_then(|id| host.item_key(&id)) else { return };
    for player in host.players().server_players() {
        let Some(slots) = player.inventory_slots(host) else { continue };
        for (slot, stack) in slots {
            if old_book(host, &stack)
                && let Some(guide) = mod_api::ItemStack::new(key, stack.count())
            {
                let _ = player.set_inventory_slot(host, slot, Some(guide));
            }
        }
    }
}
