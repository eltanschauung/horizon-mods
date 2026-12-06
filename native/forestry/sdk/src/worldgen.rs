//! Where the hives grow, written by gen_content.py: the placed features of
//! `data/forestry/worldgen/` and the biomes each is added to.

pub const HIVE_FEATURES: &[(&str, &[&str])] = &[
    ("forest_hive", &["minecraft:forest", "minecraft:flower_forest", "minecraft:birch_forest", "minecraft:old_growth_birch_forest", "minecraft:dark_forest", "minecraft:taiga", "minecraft:old_growth_pine_taiga", "minecraft:old_growth_spruce_taiga", "minecraft:windswept_forest"]),
    ("meadows_hive", &["minecraft:plains", "minecraft:sunflower_plains", "minecraft:meadow", "minecraft:flower_forest", "minecraft:cherry_grove"]),
    ("modest_hive", &["minecraft:desert", "minecraft:savanna", "minecraft:savanna_plateau", "minecraft:badlands", "minecraft:wooded_badlands", "minecraft:eroded_badlands"]),
    ("tropical_hive", &["minecraft:jungle", "minecraft:bamboo_jungle", "minecraft:sparse_jungle"]),
    ("ender_hive", &["minecraft:end_highlands", "minecraft:end_midlands", "minecraft:small_end_islands", "minecraft:end_barrens"]),
    ("wintry_hive", &["minecraft:snowy_plains", "minecraft:snowy_taiga", "minecraft:ice_spikes", "minecraft:snowy_slopes", "minecraft:grove"]),
    ("marshy_hive", &["minecraft:swamp", "minecraft:mangrove_swamp"]),
];
