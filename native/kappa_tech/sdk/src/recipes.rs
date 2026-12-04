//! This mod's recipes, written by gen_content.py: handed to the server's data load
//! (`data_pack_files`) and their type sent to the clients (`datapack_sync`) for JEI.

/// The recipe types the server sends its Horizon clients.
pub const SYNCED_TYPES: &[&str] = &["minecraft:crafting"];

/// `recipe/<namespace>:<path>` and the recipe's JSON.
pub const FILES: &[(&str, &str)] = &[
    ("recipe/kappa_tech:advanced_pipe_upgrade", r##"{"type":"minecraft:crafting_shaped","category":"misc","pattern":["DRD","RUR","DRD"],"key":{"D":"kappa_tech:upgraded_kappa_alloy","R":"minecraft:redstone_block","U":"kappa_tech:improved_pipe_upgrade"},"result":{"id":"kappa_tech:advanced_pipe_upgrade","count":1}}"##),
    ("recipe/kappa_tech:basic_pipe_upgrade", r##"{"type":"minecraft:crafting_shaped","category":"misc","pattern":["ANA","NRN","ANA"],"key":{"A":"kappa_tech:kappa_alloy","N":"minecraft:iron_nugget","R":"minecraft:redstone"},"result":{"id":"kappa_tech:basic_pipe_upgrade","count":1}}"##),
    ("recipe/kappa_tech:diamond_to_obsidian_chest_upgrade", r##"{"type":"minecraft:crafting_shaped","category":"misc","pattern":["MMM","MUM","MMM"],"key":{"M":"minecraft:obsidian","U":"kappa_tech:upgraded_kappa_alloy"},"result":{"id":"kappa_tech:diamond_to_obsidian_chest_upgrade","count":1}}"##),
    ("recipe/kappa_tech:doll_charger", r##"{"type":"minecraft:crafting_shaped","category":"misc","pattern":["GAG","IRI","III"],"key":{"G":"minecraft:gold_ingot","A":"minecraft:golden_apple","I":"minecraft:iron_ingot","R":"minecraft:redstone"},"result":{"id":"kappa_tech:doll_charger","count":1}}"##),
    ("recipe/kappa_tech:fairy_jar", r##"{"type":"minecraft:crafting_shaped","category":"misc","pattern":["GNG","G G","GGG"],"key":{"G":"minecraft:glass","N":"minecraft:iron_nugget"},"result":{"id":"kappa_tech:fairy_jar","count":2}}"##),
    ("recipe/kappa_tech:gold_to_diamond_chest_upgrade", r##"{"type":"minecraft:crafting_shaped","category":"misc","pattern":["MMM","MUM","MMM"],"key":{"M":"minecraft:diamond","U":"kappa_tech:upgraded_kappa_alloy"},"result":{"id":"kappa_tech:gold_to_diamond_chest_upgrade","count":1}}"##),
    ("recipe/kappa_tech:improved_pipe_upgrade", r##"{"type":"minecraft:crafting_shaped","category":"misc","pattern":["GRG","RUR","GRG"],"key":{"G":"minecraft:gold_ingot","R":"minecraft:redstone","U":"kappa_tech:basic_pipe_upgrade"},"result":{"id":"kappa_tech:improved_pipe_upgrade","count":1}}"##),
    ("recipe/kappa_tech:iron_to_gold_chest_upgrade", r##"{"type":"minecraft:crafting_shaped","category":"misc","pattern":["MMM","MUM","MMM"],"key":{"M":"minecraft:gold_ingot","U":"kappa_tech:upgraded_kappa_alloy"},"result":{"id":"kappa_tech:iron_to_gold_chest_upgrade","count":1}}"##),
    ("recipe/kappa_tech:kappa_alloy", r##"{"type":"minecraft:crafting_shapeless","category":"misc","ingredients":["minecraft:iron_ingot","minecraft:gold_ingot"],"result":{"id":"kappa_tech:kappa_alloy","count":1}}"##),
    ("recipe/kappa_tech:kappa_boiler", r##"{"type":"minecraft:crafting_shaped","category":"misc","pattern":["III","IFI","IRI"],"key":{"I":"minecraft:iron_ingot","F":"minecraft:furnace","R":"minecraft:redstone"},"result":{"id":"kappa_tech:kappa_boiler","count":1}}"##),
    ("recipe/kappa_tech:kappa_cell", r##"{"type":"minecraft:crafting_shaped","category":"misc","pattern":["GRG","RDR","GRG"],"key":{"G":"minecraft:gold_ingot","R":"minecraft:redstone_block","D":"minecraft:diamond"},"result":{"id":"kappa_tech:kappa_cell","count":1}}"##),
    ("recipe/kappa_tech:kappa_energy_pipe", r##"{"type":"minecraft:crafting_shaped","category":"misc","pattern":["IRI"],"key":{"I":"minecraft:iron_ingot","R":"minecraft:redstone"},"result":{"id":"kappa_tech:kappa_energy_pipe","count":8}}"##),
    ("recipe/kappa_tech:kappa_extractor", r##"{"type":"minecraft:crafting_shaped","category":"misc","pattern":["IGI","IPI","IRI"],"key":{"I":"minecraft:iron_ingot","G":"minecraft:glass","P":"minecraft:piston","R":"minecraft:redstone"},"result":{"id":"kappa_tech:kappa_extractor","count":1}}"##),
    ("recipe/kappa_tech:kappa_gas_pipe", r##"{"type":"minecraft:crafting_shaped","category":"misc","pattern":["IBI"],"key":{"I":"minecraft:iron_ingot","B":"minecraft:bucket"},"result":{"id":"kappa_tech:kappa_gas_pipe","count":8}}"##),
    ("recipe/kappa_tech:kappa_item_pipe", r##"{"type":"minecraft:crafting_shaped","category":"misc","pattern":["IAI"],"key":{"I":"minecraft:iron_ingot","A":"kappa_tech:kappa_alloy"},"result":{"id":"kappa_tech:kappa_item_pipe","count":16}}"##),
    ("recipe/kappa_tech:kappa_network_cable", r##"{"type":"minecraft:crafting_shaped","category":"misc","pattern":[" A ","RGR"," A "],"key":{"A":"kappa_tech:kappa_alloy","R":"minecraft:redstone","G":"minecraft:glass"},"result":{"id":"kappa_tech:kappa_network_cable","count":8}}"##),
    ("recipe/kappa_tech:kappa_terminal", r##"{"type":"minecraft:crafting_shaped","category":"misc","pattern":["IGI","ACA","IRI"],"key":{"I":"minecraft:iron_ingot","G":"minecraft:glass","A":"kappa_tech:kappa_alloy","C":"minecraft:chest","R":"minecraft:redstone"},"result":{"id":"kappa_tech:kappa_terminal","count":1}}"##),
    ("recipe/kappa_tech:kappa_wrench", r##"{"type":"minecraft:crafting_shaped","category":"misc","pattern":["I I"," G "," I "],"key":{"I":"minecraft:iron_ingot","G":"minecraft:green_dye"},"result":{"id":"kappa_tech:kappa_wrench","count":1}}"##),
    ("recipe/kappa_tech:metallurgic_infuser", r##"{"type":"minecraft:crafting_shaped","category":"misc","pattern":["IFI","RBR","IFI"],"key":{"I":"minecraft:iron_ingot","F":"minecraft:furnace","R":"minecraft:redstone","B":"minecraft:iron_block"},"result":{"id":"kappa_tech:metallurgic_infuser","count":1}}"##),
    ("recipe/kappa_tech:moisture_turbine", r##"{"type":"minecraft:crafting_shaped","category":"misc","pattern":["III","BRB","III"],"key":{"I":"minecraft:iron_ingot","B":"minecraft:bucket","R":"minecraft:redstone"},"result":{"id":"kappa_tech:moisture_turbine","count":1}}"##),
    ("recipe/kappa_tech:netherite_chest_upgrade", r##"{"type":"minecraft:crafting_shaped","category":"misc","pattern":["MMM","MUM","MMM"],"key":{"M":"minecraft:netherite_ingot","U":"kappa_tech:upgraded_kappa_alloy"},"result":{"id":"kappa_tech:netherite_chest_upgrade","count":1}}"##),
    (
        "recipe/kappa_tech:nitori_doll",
        include_str!("../data/kappa_tech/recipe/nitori_doll.json"),
    ),
    ("recipe/kappa_tech:ultimate_pipe_upgrade", r##"{"type":"minecraft:crafting_shaped","category":"misc","pattern":["NRN","RUR","NRN"],"key":{"N":"minecraft:netherite_ingot","R":"minecraft:redstone_block","U":"kappa_tech:advanced_pipe_upgrade"},"result":{"id":"kappa_tech:ultimate_pipe_upgrade","count":1}}"##),
    ("recipe/kappa_tech:wood_to_iron_chest_upgrade", r##"{"type":"minecraft:crafting_shaped","category":"misc","pattern":["MMM","MUM","MMM"],"key":{"M":"minecraft:iron_ingot","U":"kappa_tech:upgraded_kappa_alloy"},"result":{"id":"kappa_tech:wood_to_iron_chest_upgrade","count":1}}"##),
];
