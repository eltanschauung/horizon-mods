//! Nitori's Upgraded Kappa Wrench: a Kappa Wrench that also holds FE and fires danmaku. Only a kappa
//! can craft it (`mixins/craft_lock.rs`, `mixins/craft_own.rs`) or fire it, but for an operator with
//! `/lunatic all`, who may fire it. Its danmaku and the cells
//! it calls are Touhou Items' work: it is asked with tags on the player.

use std::collections::HashMap;
use std::sync::{LazyLock, Mutex};
use std::time::{Duration, Instant};

use mod_api::{ClientHost, Compound, Flow, HostSide, InteractionResult, ItemPart, ItemPlace, ItemStack, ServerHost, Tag, Text};

use crate::machines::UPGRADED_WRENCH;

pub const CAPACITY: u32 = 1_000_000;
/// The most one insert or extract moves.
const RATE: u32 = 20_000;
const FIRE_TAG: &str = "thkaguyamod.wrench_fire";
const RECALL_TAG: &str = "thkaguyamod.wrench_recall";
const ALLOY_TAG: &str = "thkaguyamod.wrench_alloy";
/// On a kappa who carries it: the thousands of FE in their heart. And what Touhou Items asks of that
/// heart for a turret or the cells, in FE.
const HEART_FE_TAG: &str = "kappa_tech.heart_fe.";
const HEART_COST_TAG: &str = "kappa_tech.heart_cost.";
/// On a player with `/lunatic all`.
const ALL_TAG: &str = "lunatic.all_characters";
const ENERGY: &str = "energy";
/// A right-click swings the arm as well: a swing this soon after one is no left click.
const SWING: Duration = Duration::from_millis(400);

static USED: LazyLock<Mutex<HashMap<u128, Instant>>> = LazyLock::new(Default::default);

/// The wrench was just used by `player`.
pub fn note_use(player: u128) {
    if let Ok(mut u) = USED.lock() {
        u.retain(|_, t| t.elapsed() < SWING);
        u.insert(player, Instant::now());
    }
}

/// Whether `player` may take `item` out of a crafting grid.
pub fn may_craft(kappa: bool, item: &str) -> bool {
    kappa || item != UPGRADED_WRENCH
}

/// Its energy, as the game's item energy: chargers fill it, and its danmaku draws on it.
pub struct WrenchEnergy {
    item: mod_api::ItemComponentHandler,
}

impl WrenchEnergy {
    pub fn new(place: ItemPlace) -> Option<Self> {
        let component = mod_api::ComponentId::new("minecraft:custom_data")?;
        Some(Self { item: mod_api::ItemComponentHandler::new(place, component) })
    }

    fn data(&self, host: &mut dyn ServerHost) -> Compound {
        match self.item.read(host) {
            Some(Tag::Compound(c)) => c,
            _ => Compound::default(),
        }
    }

    fn set(&self, host: &mut dyn ServerHost, tx: &mod_api::Transaction, energy: u32, moved: u32) -> u32 {
        let mut data = self.data(host);
        data.insert(ENERGY.into(), Tag::Int(energy.min(CAPACITY) as i32));
        if self.item.write(host, tx, Some(Tag::Compound(data))) { moved } else { 0 }
    }
}

impl mod_api::EnergyHandler for WrenchEnergy {
    fn amount(&self, host: &mut dyn ServerHost) -> u32 {
        crate::cell::energy_in(&self.data(host)).min(CAPACITY)
    }
    fn capacity(&self, _: &mut dyn ServerHost) -> u32 {
        CAPACITY
    }
    fn insert(&self, host: &mut dyn ServerHost, tx: &mod_api::Transaction, amount: u32) -> u32 {
        let held = self.amount(host);
        match amount.min(RATE).min(CAPACITY.saturating_sub(held)) {
            0 => 0,
            went => self.set(host, tx, held + went, went),
        }
    }
    fn extract(&self, host: &mut dyn ServerHost, tx: &mod_api::Transaction, amount: u32) -> u32 {
        let held = self.amount(host);
        match amount.min(RATE).min(held) {
            0 => 0,
            came => self.set(host, tx, held - came, came),
        }
    }
}

fn energy_of(stack: &ItemStack) -> u32 {
    stack.components().map_or(0, |c| match c.as_nbt().get(&"minecraft:custom_data".into()) {
        Some(Tag::Compound(d)) => crate::cell::energy_in(d).min(CAPACITY),
        _ => 0,
    })
}

pub fn item_lines(stack: &ItemStack) -> Vec<String> {
    let f = |n: u32| crate::shrine::grouped(u64::from(n));
    vec![
        format!("§aEnergy: {}/{} FE", f(energy_of(stack)), f(CAPACITY)),
        "§7Works as a Kappa Wrench on pipes and blocks".to_owned(),
        "§7Use it in the air: danmaku, on its own FE, then on the FE you carry".to_owned(),
        "§7A hit calls three cells round the target for 3 VEXP and 10,000 FE".to_owned(),
        "§7They run on your Kappa Cells, then the wrench, then your heart".to_owned(),
        "§7Sneak + use in the air: throw a Kappa Alloy that sets up a laser turret".to_owned(),
        "§7Hit the turret with another to upgrade it, 3 times. It takes PE, and FE from the wrench or your heart".to_owned(),
        "§7Sneak + left-click: call the cells back".to_owned(),
        "§8Only Nitori can make or fire it".to_owned(),
    ]
}

/// Whether `player` has `/lunatic all` on: they may fire it, but not craft it.
fn everyone(host: &dyn ServerHost, player: u128) -> bool {
    host.player(player).and_then(|p| p.entity().tags(host)).is_some_and(|t| t.iter().any(|t| t == ALL_TAG))
}

/// Its right-click in the air, the sneaking left click, and its energy bar.
pub struct WrenchPart;

fn ask(host: &mut dyn ServerHost, player: u128, tag: &str) {
    if let Some(p) = host.player(player) {
        let _ = p.entity().add_tag(host, tag);
    }
}

/// Each tick: takes what was asked of a heart, and says what the heart of one who holds it has.
pub fn tick(host: &mut dyn ServerHost) {
    for player in host.players().server_players() {
        let id = player.uuid();
        let entity = player.entity();
        let tags = entity.tags(host).unwrap_or_default();
        for t in tags.iter().filter(|t| t.starts_with(HEART_COST_TAG)) {
            let _ = entity.remove_tag(host, t);
            if let Ok(cost) = t[HEART_COST_TAG.len()..].parse::<u64>() {
                crate::energies::take_heart_fe(host, id, cost);
            }
        }
        let holds = crate::hearts::is_kappa(id)
            && [mod_api::Hand::Main, mod_api::Hand::Off]
                .into_iter()
                .map(|hand| ItemPlace::PlayerHand { player: id, hand })
                .chain((0..36).map(|slot| ItemPlace::PlayerSlot { player: id, slot }))
                .any(|place| place.stack(host).is_some_and(|s| s.item().id(host) == UPGRADED_WRENCH));
        let shown = holds.then(|| format!("{HEART_FE_TAG}{}", crate::energies::of(host, id).heart_fe / 1000));
        for t in tags.iter().filter(|t| t.starts_with(HEART_FE_TAG) && Some(*t) != shown.as_ref()) {
            let _ = entity.remove_tag(host, t);
        }
        if let Some(shown) = shown.filter(|s| !tags.contains(s)) {
            let _ = entity.add_tag(host, &shown);
        }
    }
}

impl ItemPart for WrenchPart {
    fn item_subscribed(&self) -> &'static [Option<mod_api::HookId>] {
        &[Some(mod_api::HookId::UseItem), Some(mod_api::HookId::OnEntitySwing), Some(mod_api::HookId::ItemBar)]
    }

    fn use_item(&self, host: HostSide<'_>, event: &mut mod_api::UseItemEvent<'_>) -> Option<InteractionResult> {
        if let HostSide::Server(host) = host {
            note_use(event.player);
            if crate::hearts::is_kappa(event.player) || everyone(host, event.player) {
                let sneaks = host.player(event.player).and_then(|p| p.is_secondary_use_active(host)) == Some(true);
                ask(host, event.player, if sneaks { ALLOY_TAG } else { FIRE_TAG });
            } else if let Some(p) = host.player(event.player) {
                let _ = p.action_bar(host, Text::literal("Only Nitori can fire this"));
            }
        }
        // No swing of the arm: that is the left click's.
        Some(InteractionResult::Consume)
    }

    fn on_entity_swing(&self, host: HostSide<'_>, event: &mut mod_api::OnEntitySwingEvent<'_>) -> Flow {
        if let HostSide::Server(host) = host
            && event.hand == mod_api::Hand::Main
            && let Some(p) = host.players().server_players().into_iter().find(|p| Some(p.entity().id() as i32) == event.entity)
            && p.is_secondary_use_active(host) == Some(true)
            && !USED.lock().is_ok_and(|u| u.get(&p.uuid()).is_some_and(|t| t.elapsed() < SWING))
        {
            ask(host, p.uuid(), RECALL_TAG);
        }
        Flow::Continue
    }

    fn item_bar(&self, _: &dyn ClientHost, event: &mut mod_api::ItemBarEvent<'_>) {
        *event.bar = crate::gadget::bar_of(energy_of(event.stack), CAPACITY);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_kappa_takes_it_from_a_grid() {
        assert!(may_craft(true, UPGRADED_WRENCH));
        assert!(!may_craft(false, UPGRADED_WRENCH));
        assert!(may_craft(false, crate::machines::WRENCH));
    }
}
