//! Iron Chests' bigger chests, after the Iron Chests mod (its chest textures, GPL-3.0): iron
//! (54 slots), gold (81), diamond, obsidian and netherite (108 each). They are not crafted:
//! a chest upgrade (eight of the tier's material round an Upgraded Kappa Alloy) used on a chest
//! turns it into the next one in place, its items kept. Wood to iron, iron to gold, gold to
//! diamond, diamond to obsidian, and obsidian to netherite. Obsidian and netherite
//! chests stand up to explosions.
//!
//! A chest's slots are the game's own container, so hoppers, pipes and the Kappa Terminal's
//! cables reach them as any chest.

use mod_api::{
    BlockEntityPart, BlockPart, BlockUpdateFlags, HostTransaction, ITEMS, ItemResource, ItemStack, ModContainer,
    Screen, ScreenEvent, ServerHost,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tier {
    Iron,
    Gold,
    Diamond,
    Obsidian,
    Netherite,
}

pub const TIERS: [Tier; 5] = [Tier::Iron, Tier::Gold, Tier::Diamond, Tier::Obsidian, Tier::Netherite];

impl Tier {
    pub fn block(self) -> &'static str {
        match self {
            Self::Iron => "kappa_tech:iron_chest",
            Self::Gold => "kappa_tech:gold_chest",
            Self::Diamond => "kappa_tech:diamond_chest",
            Self::Obsidian => "kappa_tech:obsidian_chest",
            Self::Netherite => "kappa_tech:netherite_chest",
        }
    }

    /// Its menu type is named as the block is.
    pub fn menu(self) -> &'static str {
        self.block()
    }

    pub fn of_block(block: &str) -> Option<Self> {
        TIERS.into_iter().find(|t| t.block() == block)
    }

    pub fn slots(self) -> usize {
        match self {
            Self::Iron => 54,
            Self::Gold => 81,
            Self::Diamond | Self::Obsidian | Self::Netherite => 108,
        }
    }

    pub fn columns(self) -> usize {
        match self {
            Self::Iron | Self::Gold => 9,
            Self::Diamond | Self::Obsidian | Self::Netherite => 12,
        }
    }
}

/// A chest upgrade: its item, the chests it upgrades and what they become.
pub struct Upgrade {
    pub item: &'static str,
    pub from: &'static [&'static str],
    pub to: Tier,
}

pub const UPGRADES: [Upgrade; 5] = [
    Upgrade { item: "kappa_tech:wood_to_iron_chest_upgrade", from: &["minecraft:chest"], to: Tier::Iron },
    Upgrade { item: "kappa_tech:iron_to_gold_chest_upgrade", from: &["kappa_tech:iron_chest"], to: Tier::Gold },
    Upgrade { item: "kappa_tech:gold_to_diamond_chest_upgrade", from: &["kappa_tech:gold_chest"], to: Tier::Diamond },
    Upgrade {
        item: "kappa_tech:diamond_to_obsidian_chest_upgrade",
        from: &["kappa_tech:diamond_chest"],
        to: Tier::Obsidian,
    },
    Upgrade {
        item: "kappa_tech:netherite_chest_upgrade",
        from: &["kappa_tech:obsidian_chest"],
        to: Tier::Netherite,
    },
];

pub fn upgrade_of(item: &str) -> Option<&'static Upgrade> {
    UPGRADES.iter().find(|u| u.item == item)
}

/// Every slot, from every face, as a chest's.
pub fn container(tier: Tier) -> ModContainer {
    let all: Vec<usize> = (0..tier.slots()).collect();
    ModContainer { facing: None,
        slots: tier.slots(),
        faces: std::array::from_fn(|_| all.clone()),
        inputs: all.clone(),
        outputs: all,
        menu: Some(tier.menu().to_owned()),
    }
}

/// The chest's screen: its slots in rows of 9 or 12 over the player's inventory, as Iron Chests'.
pub fn screen(tier: Tier) -> Screen {
    let cols = tier.columns();
    let rows = tier.slots() / cols;
    let width = (cols * 18 + 14) as f32;
    let inventory_y = (18 + rows * 18 + 14) as f32;
    Screen { armor_x: 0., armor_y: 0., offhand_x: 0., offhand_y: 0.,
        width,
        height: inventory_y + 82.0,
        slots: (0..tier.slots()).map(|i| Some(mod_api::ScreenSlot { position: [8.0 + 18.0 * (i % cols) as f32, 18.0 + 18.0 * (i / cols) as f32], no_item_icon: None })).collect(),
        inventory_y,
        inventory_x: (width - 162.0) / 2.0 + 1.0,
        own_labels: false,
        own_background: false,
        recipe_book: None,
        recipe_book_toggle: None,
    }
}

/// A right-click on one of the chests: an upgrade in hand upgrades it, anything else opens it
/// (sneaking with an item in hand places that instead).
pub fn click_block(host: &mut dyn ServerHost, click: &mod_api::BlockClick<'_>) -> Option<()> {
    let player = host.player(click.player)?;
    let level = player.level(host)?;
    let block = level.block(host, click.pos)?.id(host);
    let held = click.stack.map(|s| s.item().id(host));
    if let Some(upgrade) = held.as_deref().and_then(upgrade_of) {
        if block == "minecraft:chest" || Tier::of_block(&block).is_some() {
            if crate::fresh_click(click.player) {
                apply(host, click, upgrade, &block);
            }
            return Some(());
        }
    }
    Tier::of_block(&block)?;
    if player.is_secondary_use_active(host) == Some(true) && click.stack.is_some() {
        return None;
    }
    if crate::fresh_click(click.player) {
        let entity = host.block_entity(level, click.pos)?;
        let _ = player.open_menu(host, entity);
    }
    Some(())
}

/// Upgrades the chest `block` at the click: its items lifted out, the new chest set down facing
/// the same way, the items put back in the same slots.
fn apply(host: &mut dyn ServerHost, click: &mod_api::BlockClick<'_>, upgrade: &Upgrade, block: &str) {
    let say = |host: &mut dyn ServerHost, line: &str| crate::action_bar(host, click.player, line.to_owned());
    if !upgrade.from.contains(&block) {
        let from: Vec<&str> = upgrade.from.iter().map(|b| name_of(b)).collect();
        say(host, &format!("This upgrade goes on {}", from.join(" or ")));
        return;
    }
    let Some(player) = host.player(click.player) else { return };
    let Some(level) = player.level(host) else { return };
    let pos = click.pos;
    if block == "minecraft:chest" && level.block_property(host, pos, "type").is_some_and(|t| t != "single") {
        say(host, "Only a single chest can be upgraded");
        return;
    }
    let facing = level.block_property(host, pos, "facing").unwrap_or_else(|| "north".to_owned());
    let Some(state) = host.block_state_id(&format!("{}[facing={facing}]", upgrade.to.block())) else { return };
    // The old chest's items, slot by slot, taken out so that replacing it drops none.
    let Some(from) = level.capability(host, &ITEMS, pos, None) else { return };
    let size = from.size(host);
    let items: Vec<Option<ItemStack>> = (0..size)
        .map(|i| {
            let amount = from.amount(host, i);
            from.resource(host, i).and_then(|r| r.to_stack(amount))
        })
        .collect();
    let lifted = host
        .transaction(|host, tx| {
            for (i, stack) in items.iter().enumerate() {
                if let Some(stack) = stack {
                    let resource = ItemResource::of(stack);
                    if from.extract(host, tx, i, &resource, stack.count()) != stack.count() {
                        return Err(());
                    }
                }
            }
            Ok(())
        })
        .is_ok();
    if !lifted {
        say(host, "The chest's items wouldn't come out");
        return;
    }
    let placed = level.set_block(host, pos, state, BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS).unwrap_or(false);
    // Into the new chest (or, if it wasn't set down, back into the old one), slot for slot;
    // what doesn't go in is dropped there.
    let mut spilled: Vec<ItemStack> = Vec::new();
    match level.capability(host, &ITEMS, pos, None) {
        Some(to) => {
            for (i, stack) in items.into_iter().enumerate() {
                let Some(stack) = stack else { continue };
                let resource = ItemResource::of(&stack);
                let count = stack.count();
                let went = host.transaction(|host, tx| Ok::<_, ()>(to.insert(host, tx, i, &resource, count))).unwrap_or(0);
                let went = if went < count {
                    went + host.transaction(|host, tx| Ok::<_, ()>(to.insert_any(host, tx, &resource, count - went))).unwrap_or(0)
                } else {
                    went
                };
                if let Some(left) = resource.to_stack(count.saturating_sub(went)) {
                    spilled.push(left);
                }
            }
        }
        None => spilled.extend(items.into_iter().flatten()),
    }
    for stack in spilled {
        crate::drop_stack(host, level, pos, stack);
    }
    if !placed {
        say(host, "The chest couldn't be upgraded here");
        return;
    }
    crate::take_from_hand(host, click.player, click.hand);
    crate::sound(host, level, pos, "minecraft:block.smithing_table.use", 0.8, 1.0);
    say(host, &format!("Upgraded to {}", name_of(upgrade.to.block())));
}

fn name_of(block: &str) -> &'static str {
    match block {
        "minecraft:chest" => "a wooden chest",
        "kappa_tech:iron_chest" => "an Iron Chest",
        "kappa_tech:gold_chest" => "a Gold Chest",
        "kappa_tech:diamond_chest" => "a Diamond Chest",
        "kappa_tech:obsidian_chest" => "an Obsidian Chest",
        "kappa_tech:netherite_chest" => "a Netherite Chest",
        _ => "a chest",
    }
}

pub struct ChestPart;

#[mod_api::horizon_part]
impl BlockPart for ChestPart {}

#[mod_api::horizon_part]
impl BlockEntityPart for ChestPart {
    fn screen(&self, _: &dyn mod_api::Host, event: &mut ScreenEvent<'_>) -> Option<Screen> {
        Tier::of_block(event.block).map(screen)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tiers_hold_what_iron_chests_hold_and_fit_their_rows() {
        let slots: Vec<usize> = TIERS.iter().map(|t| t.slots()).collect();
        assert_eq!(slots, [54, 81, 108, 108, 108]);
        for t in TIERS {
            assert_eq!(t.slots() % t.columns(), 0);
            assert_eq!(Tier::of_block(t.block()), Some(t));
            // A menu holds at most 256 slots of its own.
            assert!(t.slots() <= 256);
        }
    }

    #[test]
    fn each_upgrade_goes_up_one_tier_from_wood() {
        assert_eq!(upgrade_of("kappa_tech:wood_to_iron_chest_upgrade").map(|u| u.to), Some(Tier::Iron));
        for (i, u) in UPGRADES.iter().enumerate().skip(1) {
            assert!(u.from.contains(&TIERS[i - 1].block()), "{}", u.item);
            assert_eq!(u.to, TIERS[i]);
        }
    }

    #[test]
    fn the_screen_fits_the_inventory_under_the_slots() {
        let s = screen(Tier::Diamond);
        assert_eq!(s.width, 230.0);
        assert_eq!(s.slots.len(), 108);
        assert_eq!(s.slots[107], Some([8.0 + 18.0 * 11.0, 18.0 + 18.0 * 8.0]));
        assert_eq!(s.inventory_y, 194.0);
        assert_eq!(s.inventory_x, 35.0);
        assert_eq!(screen(Tier::Iron).inventory_x, 8.0);
    }
}
