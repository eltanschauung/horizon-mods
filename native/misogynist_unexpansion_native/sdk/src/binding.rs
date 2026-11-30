//! No Curse of Binding: whatever a player carries with it (worn, in the inventory, or a book)
//! has Curse of Vanishing in its place, checked every second. The content mod keeps it out of
//! loot and trades, so nothing gives it any more.
use mod_api::{Compound, LevelRef, ServerHost, Tag};

const BINDING: &str = "minecraft:binding_curse";
const VANISHING: &str = "minecraft:vanishing_curse";
const COMPONENTS: [&str; 2] = ["minecraft:enchantments", "minecraft:stored_enchantments"];

/// The enchantment list with binding swapped for vanishing (kept at vanishing's own level when it
/// already has one), or None when there was no binding. Handles both the bare map and the older
/// `{levels: {...}}` form.
fn swapped(value: &Tag) -> Option<Tag> {
    let (levels, wrapped) = match value.get("levels") {
        Some(Tag::Compound(levels)) => (levels, true),
        _ => match value {
            Tag::Compound(levels) => (levels, false),
            _ => return None,
        },
    };
    if !levels.contains_key(&BINDING.into()) {
        return None;
    }
    let mut levels: Compound = levels.clone();
    levels.remove(&BINDING.into());
    levels.entry(VANISHING.into()).or_insert(Tag::Int(1));
    if wrapped {
        let Tag::Compound(mut outer) = value.clone() else { return None };
        outer.insert("levels".into(), Tag::Compound(levels));
        Some(Tag::Compound(outer))
    } else {
        Some(Tag::Compound(levels))
    }
}

/// The patch that takes binding off a stack's components, if it has any.
fn patch_for(components: &Compound) -> Option<Compound> {
    let mut patch = Compound::new();
    for id in COMPONENTS {
        if let Some(new) = components.get(&id.into()).and_then(swapped) {
            patch.insert(id.into(), new);
        }
    }
    (!patch.is_empty()).then_some(patch)
}

/// Every online player in : binding swapped for vanishing on each slot that has it.
pub fn scan(host: &mut dyn ServerHost, level: LevelRef) {
    for player in level.online_players(host).unwrap_or_default() {
        for (slot, mut stack) in player.inventory_slots(host).unwrap_or_default() {
            let Some(patch) = stack.components().and_then(|c| patch_for(c.as_nbt())) else { continue };
            if stack.apply_components(&patch).is_ok() {
                let _ = player.set_inventory_slot(host, slot, Some(stack));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn levels(pairs: &[(&str, i32)]) -> Compound {
        pairs.iter().map(|(k, v)| ((*k).into(), Tag::Int(*v))).collect()
    }

    #[test]
    fn binding_becomes_vanishing() {
        let c: Compound = [("minecraft:enchantments".into(), Tag::Compound(levels(&[(BINDING, 1), ("minecraft:protection", 4)])))]
            .into_iter()
            .collect();
        let patch = patch_for(&c).unwrap();
        let Some(Tag::Compound(out)) = patch.get(&"minecraft:enchantments".into()) else { panic!() };
        assert_eq!(out, &levels(&[("minecraft:protection", 4), (VANISHING, 1)]));
    }

    #[test]
    fn books_and_wrapped_lists_too() {
        let mut outer = Compound::new();
        outer.insert("levels".into(), Tag::Compound(levels(&[(BINDING, 1), (VANISHING, 1)])));
        let c: Compound = [("minecraft:stored_enchantments".into(), Tag::Compound(outer))].into_iter().collect();
        let patch = patch_for(&c).unwrap();
        let out = patch.get(&"minecraft:stored_enchantments".into()).unwrap().get("levels").unwrap();
        assert_eq!(out, &Tag::Compound(levels(&[(VANISHING, 1)])));
    }

    #[test]
    fn nothing_without_binding() {
        let c: Compound = [("minecraft:enchantments".into(), Tag::Compound(levels(&[(VANISHING, 1)])))].into_iter().collect();
        assert!(patch_for(&c).is_none());
    }
}
