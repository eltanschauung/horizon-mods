//! Forestry's bees for Horizon: a port of the apiculture of Forestry for Minecraft 1.7.10 (4.2.16,
//! by SirSengir and contributors, LGPL-3.0), with Forestry's own textures.
//!
//! - Seven kinds of hive grow in the world (`gen_content.py`, `worldgen.rs`); broken, a hive gives
//!   a princess, a drone and its comb (`hives.rs`).
//! - Bees are items with genomes (`genetics.rs`, `bees.rs`): 44 species in Forestry's branches, 13
//!   chromosomes, Forestry's mutations and their restrictions.
//! - The Apiary and the Bee House breed and keep them (`housing.rs`), by Forestry's rules: the
//!   climate, the time of day, the weather, the sky and flowers about them (`env.rs`).
//! - The Centrifuge spins combs into beeswax, honey drops and the rest (`centrifuge.rs`).
//! - The Beealyzer shows a bee's genes; the Scoop takes hives quickly.
//! - Steadfast drones lie in dungeons, and the naturalist's bees in village houses (`loot.rs`).

mod bees;
mod centrifuge;
mod env;
mod genetics;
mod hives;
mod housing;
mod loot;
mod recipes;
mod species;
mod worldgen;

use std::collections::HashMap;
use std::sync::{LazyLock, Mutex};
use std::time::{Duration, Instant};

use mod_api::{
    Flow, Hand, Host, HostSide, HostTransaction, InteractionResult, ItemPlace, ItemResource, ItemStack, LevelRef, Registrar,
    RegistrationContext, RightClickBlockEvent, ServerHost, ServerTickEvent, ServerTickPhase, Text,
};

use crate::genetics::Kind;

#[derive(Default)]
struct Mod;

pub fn tooltip_for(item: &str) -> Option<&'static str> {
    Some(match item {
        housing::APIARY => "Breeds and keeps bees: a princess or queen, a drone, and up to three frames",
        housing::BEE_HOUSE => "A simple home for bees: a quarter of an Apiary's yield, no mutations, long-lived queens",
        centrifuge::CENTRIFUGE => "Spins combs into wax, drops and more. 20 FE a tick, or sneak and right-click it with an empty hand to crank it",
        housing::FRAME => "Goes in an Apiary: doubles its yield while it lasts",
        "forestry:scoop" => "Takes hives quickly",
        bees::BEEALYZER => "Right-click with a bee in your other hand to analyze it, for a honey drop or honeydew",
        "forestry:impregnated_casing" => "The heart of an Apiary",
        _ => return None,
    })
}

const TOOLTIP_ITEMS: &[&str] = &[
    "forestry:bee_drone",
    "forestry:bee_princess",
    "forestry:bee_queen",
    housing::APIARY,
    housing::BEE_HOUSE,
    centrifuge::CENTRIFUGE,
    housing::FRAME,
    "forestry:scoop",
    bees::BEEALYZER,
    "forestry:impregnated_casing",
];

static LAST_CLICK: LazyLock<Mutex<HashMap<u128, Instant>>> = LazyLock::new(Default::default);
const CLICK_GAP: Duration = Duration::from_millis(250);

/// Both hands' clicks arrive: only the first of a quick pair counts.
pub(crate) fn fresh_click(player: u128) -> bool {
    let Ok(mut clicks) = LAST_CLICK.lock() else { return true };
    let now = Instant::now();
    let fresh = clicks.get(&player).is_none_or(|at| now.duration_since(*at) >= CLICK_GAP);
    clicks.insert(player, now);
    fresh
}

pub(crate) fn stack_of(host: &dyn Host, item: &str) -> Option<ItemStack> {
    let key = host.item_key(&mod_api::Identifier::parse(item).ok()?)?;
    ItemStack::new(key, 1)
}

/// Whether the chunk holding `pos` is loaded (the host finds only loaded chunks).
pub(crate) fn is_loaded_at(host: &dyn ServerHost, level: LevelRef, pos: [i32; 3]) -> bool {
    host.chunk(level, [pos[0] >> 4, pos[2] >> 4]).is_some()
}

pub(crate) fn block_at(host: &dyn ServerHost, level: LevelRef, pos: [i32; 3]) -> Option<String> {
    Some(level.block(host, pos)?.id(host))
}

fn action_bar(host: &mut dyn ServerHost, player: u128, line: impl Into<String>) {
    if let Some(p) = host.player(player) {
        let _ = p.action_bar(host, Text::literal(line.into()));
    }
}

/// Takes one of `items` from the player's inventory: whether there was one. Creative players
/// keep theirs.
fn take_one(host: &mut dyn ServerHost, player: u128, items: &[&str]) -> bool {
    if host.player(player).and_then(|p| p.has_infinite_materials(host)) == Some(true) {
        return true;
    }
    for slot in 0..41 {
        let place = ItemPlace::PlayerSlot { player, slot };
        let Some(stack) = place.stack(host) else { continue };
        if !items.contains(&stack.item().id(host).as_str()) {
            continue;
        }
        let resource = ItemResource::of(&stack);
        if host.transaction(|host, tx| Ok::<_, ()>(place.extract(host, tx, &resource, 1) == 1)).unwrap_or(false) {
            return true;
        }
    }
    false
}

/// The Beealyzer, used with a bee in the other hand: its genome is shown from now on, for a
/// honey drop or honeydew (as Forestry's took).
pub(crate) fn analyze(host: &mut dyn ServerHost, player: u128) -> Option<InteractionResult> {
    let place = ItemPlace::PlayerHand { player, hand: Hand::Off };
    let Some((kind, bee)) = place.stack(host).and_then(|s| bees::bee_of(host, &s)) else {
        action_bar(host, player, "Hold a bee in your other hand to analyze it");
        return Some(InteractionResult::SuccessServer);
    };
    if bee.analyzed {
        action_bar(host, player, format!("{}: already analyzed", bee.display_name(kind)));
        return Some(InteractionResult::SuccessServer);
    }
    if !take_one(host, player, &["forestry:honey_drop", "forestry:honeydew"]) {
        action_bar(host, player, "The Beealyzer needs a honey drop or honeydew");
        return Some(InteractionResult::SuccessServer);
    }
    let mut known = bee.clone();
    known.analyzed = true;
    let Some(patch) = bees::bee_patch(host, kind, &known) else { return Some(InteractionResult::SuccessServer) };
    let _ = host.transaction(|host, tx| Ok::<_, ()>(place.edit(host, tx, |s| {
        let _ = s.apply_components(&patch);
    })));
    let g = &known.genome;
    action_bar(host, player, format!("{}: {}", known.display_name(kind), if g.pure(genetics::C_SPECIES) {
        "pure-bred".to_owned()
    } else {
        format!("hybrid with {}", g.secondary_species().name)
    }));
    Some(InteractionResult::SuccessServer)
}

#[mod_api::horizon_mod]
impl mod_api::Hooks for Mod {
    fn register(&self, r: &mut dyn Registrar, _: &RegistrationContext) {
        for id in TOOLTIP_ITEMS {
            let key = r.item_key(id);
            r.item_part(key, bees::Tooltips);
        }
        for bee_house in [false, true] {
            let block = if bee_house { housing::BEE_HOUSE } else { housing::APIARY };
            let t = r.block_entity_type(block.trim_start_matches("forestry:")).blocks(&[block]).build();
            let _ = r.block_entity_part(&t, housing::HousePart { bee_house });
            let key = r.block_key(block);
            r.block_container(&key, housing::container(bee_house));
        }
        let t = r.block_entity_type("centrifuge").blocks(&[centrifuge::CENTRIFUGE]).build();
        let _ = r.block_entity_part(&t, centrifuge::CentrifugePart);
        let key = r.block_key(centrifuge::CENTRIFUGE);
        r.block_energy(&key, centrifuge::buffer());
        r.block_container(&key, centrifuge::container());
        // The hives, added to their biomes' vegetation.
        for (hive, biomes) in worldgen::HIVE_FEATURES {
            let _ = r.declare_biome_modifier(
                hive,
                mod_api::BiomeModifier {
                    biomes: biomes.iter().map(|b| (*b).to_owned()).collect(),
                    operation: mod_api::BiomeModifierOperation::AddFeatures {
                        features: vec![format!("forestry:{hive}")],
                        step: "vegetal_decoration".into(),
                    },
                },
            );
        }
    }

    fn right_click_block(&self, host: HostSide<'_>, event: &mut RightClickBlockEvent<'_>) -> Flow {
        let HostSide::Server(host) = host else { return Flow::Continue };
        let handled = housing::click_block(host, event.click).is_some() || centrifuge::click_block(host, event.click).is_some();
        if handled {
            *event.cancellation_result = InteractionResult::SuccessServer;
            return Flow::Cancel;
        }
        Flow::Continue
    }

    /// A hive's bees and comb, into the drops of its (empty) loot table.
    fn loot_drops(&self, host: &mut dyn ServerHost, event: &mut mod_api::LootDropsEvent<'_>) {
        let Some(block) = event.context.table.strip_prefix("forestry:blocks/") else { return };
        let Some(hive) = hives::hive(&format!("forestry:{block}")) else { return };
        let mut rng = genetics::Rng::new(housing::seed(event.context.block.map_or([0; 3], |(p, _)| p)));
        for drop in hives::roll(hive, &mut rng) {
            let stack = match drop {
                hives::Drop::Bee(kind, bee) => bees::bee_stack(host, kind, &bee, 1),
                hives::Drop::Item(id) => stack_of(host, id),
            };
            if let Some(stack) = stack {
                event.drops.push(stack);
            }
        }
    }

    fn loot_table_load(&self, _: &dyn mod_api::DataLoadContext, event: &mut mod_api::LootTableLoadEvent<'_>) {
        loot::add(event.id, event.table);
    }

    /// The recipes, handed to the server's data load: a native package's own `data/` recipes are
    /// not loaded.
    fn data_pack_files(&self, _: &mut dyn ServerHost, event: &mut mod_api::DataPackFilesEvent<'_>) {
        for (path, json) in recipes::FILES {
            event.files.push(((*path).to_owned(), json.as_bytes().to_vec()));
        }
    }

    fn datapack_sync(&self, _: &mut dyn ServerHost, event: &mut mod_api::DatapackSyncEvent<'_>) {
        for kind in recipes::SYNCED_TYPES {
            if !event.recipe_types.iter().any(|t| t == kind) {
                event.recipe_types.push((*kind).to_owned());
            }
        }
    }

    fn server_tick(&self, host: &mut dyn ServerHost, event: &mut ServerTickEvent<'_>) {
        if !matches!(event.phase, ServerTickPhase::ServerTickEnd { world_running: true }) {
            return;
        }
        env::tick(host);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_recipe_type_is_synced() {
        for (path, json) in recipes::FILES {
            let at = json.find("\"type\":\"").expect(path) + 8;
            let kind = &json[at..at + json[at..].find('"').unwrap()];
            assert!(recipes::SYNCED_TYPES.contains(&kind), "{path}: {kind}");
        }
        assert!(recipes::FILES.len() >= 15);
    }

    #[test]
    fn every_tooltip_item_has_a_line_or_is_a_bee() {
        for item in TOOLTIP_ITEMS {
            assert!(tooltip_for(item).is_some() || Kind::of_item(item).is_some(), "{item}");
        }
    }

    #[test]
    fn every_product_and_drop_is_an_item_of_this_mod_or_the_game() {
        let mut ids: Vec<&str> = Vec::new();
        for s in &species::SPECIES {
            ids.extend(s.products.iter().chain(s.specialties).map(|(i, _)| *i));
        }
        for r in centrifuge::RECIPES {
            ids.push(r.input);
            ids.extend(r.outputs.iter().map(|o| o.0));
        }
        for h in hives::HIVES {
            ids.push(h.comb);
        }
        let lang = include_str!("../assets/forestry/lang/en_us.json");
        for id in ids {
            if let Some(path) = id.strip_prefix("forestry:") {
                assert!(lang.contains(&format!("\"item.forestry.{path}\"")), "{id}");
            } else {
                assert!(id.starts_with("minecraft:"), "{id}");
            }
        }
    }

    #[test]
    fn every_hive_grows_somewhere() {
        for h in hives::HIVES {
            let id = h.block.trim_start_matches("forestry:");
            assert!(worldgen::HIVE_FEATURES.iter().any(|(f, b)| *f == id && !b.is_empty()), "{id}");
        }
    }
}
