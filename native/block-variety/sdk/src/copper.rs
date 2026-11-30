//! Copper never ages and isn't waxed. Its random tick, the only way it ages, is cancelled, and
//! honeycomb does nothing on it. Every stage is in the chisel's copper group instead (gen.py).
use mod_api::*;

/// Every block that ages in vanilla 26.3: each one honeycomb waxes.
pub const WEATHERING: &[&str] = &[
    "minecraft:chiseled_copper",
    "minecraft:copper_bars",
    "minecraft:copper_block",
    "minecraft:copper_bulb",
    "minecraft:copper_chain",
    "minecraft:copper_chest",
    "minecraft:copper_door",
    "minecraft:copper_golem_statue",
    "minecraft:copper_grate",
    "minecraft:copper_lantern",
    "minecraft:copper_trapdoor",
    "minecraft:cut_copper",
    "minecraft:cut_copper_slab",
    "minecraft:cut_copper_stairs",
    "minecraft:exposed_chiseled_copper",
    "minecraft:exposed_copper",
    "minecraft:exposed_copper_bars",
    "minecraft:exposed_copper_bulb",
    "minecraft:exposed_copper_chain",
    "minecraft:exposed_copper_chest",
    "minecraft:exposed_copper_door",
    "minecraft:exposed_copper_golem_statue",
    "minecraft:exposed_copper_grate",
    "minecraft:exposed_copper_lantern",
    "minecraft:exposed_copper_trapdoor",
    "minecraft:exposed_cut_copper",
    "minecraft:exposed_cut_copper_slab",
    "minecraft:exposed_cut_copper_stairs",
    "minecraft:exposed_lightning_rod",
    "minecraft:lightning_rod",
    "minecraft:oxidized_chiseled_copper",
    "minecraft:oxidized_copper",
    "minecraft:oxidized_copper_bars",
    "minecraft:oxidized_copper_bulb",
    "minecraft:oxidized_copper_chain",
    "minecraft:oxidized_copper_chest",
    "minecraft:oxidized_copper_door",
    "minecraft:oxidized_copper_golem_statue",
    "minecraft:oxidized_copper_grate",
    "minecraft:oxidized_copper_lantern",
    "minecraft:oxidized_copper_trapdoor",
    "minecraft:oxidized_cut_copper",
    "minecraft:oxidized_cut_copper_slab",
    "minecraft:oxidized_cut_copper_stairs",
    "minecraft:oxidized_lightning_rod",
    "minecraft:weathered_chiseled_copper",
    "minecraft:weathered_copper",
    "minecraft:weathered_copper_bars",
    "minecraft:weathered_copper_bulb",
    "minecraft:weathered_copper_chain",
    "minecraft:weathered_copper_chest",
    "minecraft:weathered_copper_door",
    "minecraft:weathered_copper_golem_statue",
    "minecraft:weathered_copper_grate",
    "minecraft:weathered_copper_lantern",
    "minecraft:weathered_copper_trapdoor",
    "minecraft:weathered_cut_copper",
    "minecraft:weathered_cut_copper_slab",
    "minecraft:weathered_cut_copper_stairs",
    "minecraft:weathered_lightning_rod",
];

/// Whether `block` is copper that would age.
pub fn weathers(block: &str) -> bool {
    WEATHERING.contains(&block)
}

/// Attached to every [`WEATHERING`] block: its random tick never runs.
pub struct Unaging;

#[mod_api::horizon_part]
impl BlockPart for Unaging {
    fn random_tick(&self, _: &mut dyn LevelWriteHost, _: &mut RandomTickEvent) -> Flow {
        Flow::Cancel
    }
}
