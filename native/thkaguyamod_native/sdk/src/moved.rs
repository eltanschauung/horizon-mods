//! The characters' own weapons are Lunatic's items, in its tag [`TAG`]; what they do is still here.
//! One from before, of this mod, turns into Lunatic's where a player carries it. Without Lunatic it
//! stays, and does what it did.

use mod_api::{Host, Identifier, ItemPlace, ItemResource, ItemStack, HostTransaction as _, ServerHost};

pub const TAG: &str = "lunatic:character_weapons";

const OLD: &str = "thkaguyamod:";
const NEW: &str = "lunatic:";

pub const MOVED: [&str; 14] = [
    "gap_pearl",
    "iku_ribbon",
    "kogasa_parasol",
    "momiji_scimitar",
    "murasa_anchor",
    "nue_trident",
    "ran_shikigami_card",
    "reisen_gun",
    "roukanken",
    "suwako_iron_ring",
    "tenshi_keystone_drill",
    "third_eye",
    "throwing_knives",
    "yuyuko_fan",
];

/// The name of one of them, by its id in Lunatic.
pub fn name(id: &str) -> Option<&str> {
    id.strip_prefix(NEW).filter(|n| MOVED.contains(n))
}

/// Its id, Lunatic's for an old one too.
fn known(id: String) -> String {
    match id.strip_prefix(OLD).filter(|n| MOVED.contains(n)) {
        Some(n) => format!("{NEW}{n}"),
        None => id,
    }
}

/// What `stack` is, an old one being what it turns into.
pub fn id(host: &dyn Host, stack: &ItemStack) -> String {
    known(stack.item().id(host))
}

/// An old one in the acting player's `slot` turns into Lunatic's, worn and enchanted as it was.
pub fn turn(host: &mut dyn ServerHost, slot: i32, stack: &ItemStack) -> bool {
    let old = stack.item().id(host);
    let new = known(old.clone());
    if new == old {
        return false;
    }
    let Some(key) = Identifier::parse(&new).ok().and_then(|id| host.item_key(&id)) else { return false };
    let Some(player) = host.players().acting_player() else { return false };
    let place = ItemPlace::PlayerSlot { player: player.uuid(), slot };
    let Some(is) = place.stack(host).filter(|s| s.item().id(host) == old) else { return false };
    let mut to = ItemStack::of(key);
    if let Some(c) = is.components()
        && to.set_components(c.as_nbt().clone()).is_err()
    {
        return false;
    }
    if is.damage_component().is_some() {
        to.set_damage(is.damage());
    }
    let (to, count) = (ItemResource::of(&to), place.amount(host));
    host.transaction(|host, tx| if place.exchange(host, tx, &to, count) == count { Ok(()) } else { Err(()) }).is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_theirs_moved() {
        assert_eq!(known("thkaguyamod:roukanken".into()), "lunatic:roukanken");
        assert_eq!(known("thkaguyamod:hakurouken".into()), "thkaguyamod:hakurouken");
        assert_eq!(name("lunatic:reisen_gun"), Some("reisen_gun"));
        assert_eq!(name("lunatic:yuuka_parasol"), None);
    }

    #[test]
    fn each_was_an_item_here() {
        assert!(MOVED.iter().all(|n| crate::sdk::ITEMS.contains(&format!("{OLD}{n}").as_str())));
    }
}
