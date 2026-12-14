//! The Kappa Guide: crafted (and listed in JEI) as its own item, and turned into the written
//! book it stands for once it is in a player's inventory, since only written books open.

use mod_api::{Compound, Host, ItemStack, ServerHost, Tag};

pub const GUIDE: &str = "kappa_tech:kappa_guide";

/// The readable guide: a written book with the guide's pages and its teal cover.
pub fn book(host: &dyn Host, count: u32) -> Option<ItemStack> {
    let item = host.item_key(&mod_api::Identifier::parse("minecraft:written_book").ok()?)?;
    let mut stack = ItemStack::new(item, count.max(1))?;
    let mut patch = Compound::new();
    patch.insert("minecraft:written_book_content".into(), crate::guide_pages::content());
    patch.insert("minecraft:item_model".into(), Tag::String(GUIDE.into()));
    stack.apply_components(&patch).ok()?;
    Some(stack)
}

/// Every 10 ticks: each Kappa Guide in a player's inventory becomes the book.
pub fn tick(host: &mut dyn ServerHost) {
    for player in host.players().server_players() {
        let Some(slots) = player.inventory_slots(host) else { continue };
        for (slot, stack) in slots {
            if stack.item().id(host) == GUIDE
                && let Some(book) = book(host, stack.count())
            {
                let _ = player.set_inventory_slot(host, slot, Some(book));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use mod_api::Tag;

    #[test]
    fn the_book_has_its_title_author_and_pages() {
        let Tag::Compound(book) = crate::guide_pages::content() else { panic!("a compound") };
        let get = |k: &'static str| book.iter().find(|(key, _)| key.to_string_lossy() == k).map(|(_, v)| v.clone());
        assert!(matches!(get("author"), Some(Tag::String(a)) if a.to_string_lossy() == "Nitori Kawashiro"));
        assert!(matches!(get("resolved"), Some(Tag::Byte(1))));
        let Some(Tag::List(pages)) = get("pages") else { panic!("pages") };
        assert!(pages.len() > 30);
    }
}
