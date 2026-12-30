//! The characters' weapons wear with use but never break: at the last of their durability they do
//! nothing until repaired. Lunatic does the same for the rest of what it gives (its `wear`), and
//! keeps a spent one from being used at all; here is what the powers of this mod's cost them.

use std::time::Duration;

use mod_api::{Hand, Host, HostTransaction as _, ItemPlace, ItemStack, ServerHost, Text};

use crate::sdk::{Caster, SpellHost};

const UNBREAKING: &str = "minecraft:unbreaking";

/// Those that wear. The gun and the knives have a charge of their own, and the pearl has no end.
pub const KEPT: [&str; 12] = [
    "lunatic:alice_grimoire",
    "lunatic:iku_ribbon",
    "lunatic:kogasa_parasol",
    "lunatic:momiji_scimitar",
    "lunatic:murasa_anchor",
    "lunatic:nue_trident",
    "lunatic:patchouli_grimoire",
    "lunatic:ran_shikigami_card",
    "lunatic:roukanken",
    "lunatic:suwako_iron_ring",
    "lunatic:tenshi_keystone_drill",
    "lunatic:yuyuko_fan",
];

fn most(host: &dyn Host, stack: &ItemStack) -> Option<u32> {
    if !KEPT.contains(&stack.item().id(host).as_str()) {
        return None;
    }
    host.max_damage(stack.item()).filter(|m| *m > 1)
}

/// The damage after `by` more: one short of breaking at the most.
pub fn after(damage: u32, by: u32, most: u32) -> u32 {
    damage.saturating_add(by).min(most - 1).max(damage)
}

/// Whether `stack` has nothing left in it.
pub fn spent(host: &dyn Host, stack: &ItemStack) -> bool {
    most(host, stack).is_some_and(|m| stack.damage() + 1 >= m)
}

/// Wear the game is about to put on `stack`, so that it is not its last.
pub fn capped(host: &dyn Host, stack: &ItemStack, amount: i32) -> i32 {
    match most(host, stack) {
        Some(m) => amount.min((m - 1).saturating_sub(stack.damage()) as i32),
        None => amount,
    }
}

/// A power of the one in `p`'s `hand` was used.
pub fn wear(host: &mut dyn ServerHost, p: &Caster, hand: Hand) {
    if p.free || p.game_mode == 1 {
        return;
    }
    let place = ItemPlace::PlayerHand { player: p.uuid, hand };
    let Some(stack) = place.stack(host) else { return };
    let Some(most) = most(host, &stack) else { return };
    if !crate::gun::costs(crate::enchants::level(host, &stack, UNBREAKING), crate::roll(1000) as f32 / 1000.0) {
        return;
    }
    let damage = after(stack.damage(), 1, most);
    let done = host.transaction(|host, tx| place.edit(host, tx, |s| s.set_damage(damage)).then_some(()).ok_or(()));
    if done.is_ok() && damage + 1 >= most && stack.damage() + 1 < most {
        say(host, p);
    }
}

pub fn say(host: &mut dyn ServerHost, p: &Caster) {
    if crate::items::cooled(p.uuid, "worn_out", Duration::from_secs(2)) {
        host.action_bar(p.uuid, Text::literal("Worn out: repair it on an anvil"));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_last_point_always_stays() {
        assert_eq!(after(0, 1, 500), 1);
        assert_eq!(after(498, 1, 500), 499);
        assert_eq!(after(499, 7, 500), 499);
    }
}
