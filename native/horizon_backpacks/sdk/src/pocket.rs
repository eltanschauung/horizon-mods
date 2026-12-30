//! Letty's extra row (Lunatic's Letty Whiterock): nine slots of her own, kept on the player and not
//! in any backpack. The backpack key opens it, alone or under the backpack she wears. It drops with
//! the rest of her things when she dies, but for what is soulbound; and someone who is no longer her
//! can still get at what was left in it.

use mod_api::{
    AttachedItems, AttachmentType, GameRuleValue, Holder, ITEM_STACKS, ItemDrop, ItemResource, ItemStack, LivingDeathPostEvent,
    LivingDropsEvent, PlayerRef, ServerHost, StackList, Tag,
};

pub const SLOTS: usize = 9;
/// The tag Lunatic gives a player for their character.
const LETTY: &str = "lunatic.character.Letty_Whiterock";

static ROW: AttachmentType<StackList<ItemResource>> = AttachmentType {
    namespace: "horizon_backpacks",
    name: "row",
    default: Vec::new,
    codec: Some(ITEM_STACKS),
    copy_on_death: true,
    sync: false,
};

pub fn is_letty(host: &dyn ServerHost, player: PlayerRef) -> bool {
    player.entity().tags(host).is_some_and(|tags| tags.iter().any(|t| t == LETTY))
}

/// The row's slots.
pub fn items(player: u128) -> Option<AttachedItems> {
    AttachedItems::new(&ROW, Holder::Player(player), SLOTS, 99, |_| true)
}

/// Whether `player` has the row: Letty, or whoever left something in it.
pub fn has(host: &mut dyn ServerHost, player: PlayerRef) -> bool {
    is_letty(host, player)
        || ROW.get_existing(host, Holder::Player(player.uuid())).ok().flatten().is_some_and(|row| row.iter().any(Option::is_some))
}

fn soulbound(stack: &ItemStack) -> bool {
    let Some(components) = stack.components() else { return false };
    let Some(enchantments) = components.as_nbt().get(&"minecraft:enchantments".into()) else { return false };
    let levels = enchantments.get("levels").unwrap_or(enchantments);
    matches!(levels.get("lunatic:soulbound"), Some(Tag::Int(n)) if *n > 0)
}

fn drops(host: &mut dyn ServerHost) -> bool {
    host.game_rule("minecraft:keep_inventory") == Ok(GameRuleValue::Bool(false))
}

/// The row joins what a dying player drops.
pub fn living_drops(host: &mut dyn ServerHost, event: &mut LivingDropsEvent<'_>) {
    let Some(uuid) = event.player.filter(|_| drops(host)) else { return };
    let Some(at) = host.player(uuid).and_then(|p| p.entity().position(host)) else { return };
    let holder = Holder::Player(uuid);
    let Ok(Some(mut row)) = ROW.get_existing(host, holder) else { return };
    let mut out = Vec::new();
    for cell in &mut row {
        let Some(stack) = cell.as_ref().and_then(|(item, count)| item.to_stack(*count)) else { continue };
        if !soulbound(&stack) {
            *cell = None;
            out.push(ItemDrop::new(stack, at, [0.0, 0.18, 0.0], 40).with_thrower(Some(uuid)));
        }
    }
    if !out.is_empty() && ROW.set(host, holder, row).is_ok() {
        event.drops.extend(out);
    }
}

/// Some deaths name no drops: then what is still in the row falls here. The row is only emptied
/// with every item out.
pub fn living_death_post(host: &mut dyn ServerHost, event: &LivingDeathPostEvent<'_>) {
    let Some(player) = host.players().server_players().into_iter().find(|p| p.entity().id() == event.entity) else { return };
    if !drops(host) || player.game_mode(host) == Some(mod_api::GameMode::Spectator) {
        return;
    }
    let (Some(level), Some([x, y, z])) = (player.level(host), player.entity().position(host)) else { return };
    let holder = Holder::Player(player.uuid());
    use mod_api::HostTransaction as _;
    let _ = host.transaction(|host, _| {
        let Some(mut row) = ROW.get_existing(host, holder).map_err(|_| ())? else { return Ok(()) };
        let mut changed = false;
        for cell in &mut row {
            let Some(stack) = cell.as_ref().and_then(|(item, count)| item.to_stack(*count)) else { continue };
            if soulbound(&stack) {
                continue;
            }
            level.spawn_item_with_motion(host, x, y + 0.25, z, stack, [0.0, 0.18, 0.0], 40).map_err(|_| ())?.ok_or(())?;
            *cell = None;
            changed = true;
        }
        if changed {
            ROW.set(host, holder, row).map_err(|_| ())?;
        }
        Ok::<(), ()>(())
    });
}
