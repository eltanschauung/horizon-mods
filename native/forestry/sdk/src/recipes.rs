//! This mod's recipes, written by gen_content.py: handed to the server's data load
//! (`data_pack_files`) and their type sent to the clients (`datapack_sync`) for JEI.

/// The recipe types the server sends its Horizon clients, every one the installed mods'
/// recipes use, as Kappa Tech sends them: a type left out keeps the client's own.
pub const SYNCED_TYPES: &[&str] = &["minecraft:crafting_shaped", "minecraft:crafting_shapeless", "minecraft:crafting_transmute", "minecraft:smelting", "minecraft:blasting", "minecraft:smoking", "minecraft:campfire_cooking", "minecraft:stonecutting", "minecraft:smithing_transform", "minecraft:smithing_trim", "arcadiandream:ritual_crafting"];

/// `recipe/<namespace>:<path>` and the recipe's JSON.
pub const FILES: &[(&str, &str)] = &[
    ("recipe/forestry:ambrosia", r#####"{"type":"minecraft:crafting_shaped","category":"misc","pattern":["#Y#","XXX","###"],"key":{"#":"forestry:honeydew","X":"forestry:royal_jelly","Y":"forestry:wax_capsule"},"result":{"id":"forestry:ambrosia","count":1}}"#####),
    ("recipe/forestry:apiary", r#####"{"type":"minecraft:crafting_shaped","category":"misc","pattern":["XXX","#C#","###"],"key":{"X":"#minecraft:wooden_slabs","#":"#minecraft:planks","C":"forestry:impregnated_casing"},"result":{"id":"forestry:apiary","count":1}}"#####),
    ("recipe/forestry:bee_house", r#####"{"type":"minecraft:crafting_shaped","category":"misc","pattern":["XXX","#C#","###"],"key":{"X":"#minecraft:wooden_slabs","#":"#minecraft:planks","C":"#forestry:combs"},"result":{"id":"forestry:bee_house","count":1}}"#####),
    ("recipe/forestry:beealyzer", r#####"{"type":"minecraft:crafting_shaped","category":"misc","pattern":["X#X","X#X","RDR"],"key":{"X":"minecraft:glass_pane","#":"minecraft:iron_ingot","R":"minecraft:redstone","D":"minecraft:diamond"},"result":{"id":"forestry:beealyzer","count":1}}"#####),
    ("recipe/forestry:candle_from_beeswax", r#####"{"type":"minecraft:crafting_shapeless","category":"misc","ingredients":["forestry:beeswax","minecraft:string"],"result":{"id":"minecraft:candle","count":1}}"#####),
    ("recipe/forestry:centrifuge", r#####"{"type":"minecraft:crafting_shaped","category":"misc","pattern":["I#I","IYI","I#I"],"key":{"I":"minecraft:iron_ingot","#":"minecraft:glass","Y":"minecraft:piston"},"result":{"id":"forestry:centrifuge","count":1}}"#####),
    ("recipe/forestry:frame_untreated", r#####"{"type":"minecraft:crafting_shaped","category":"misc","pattern":["###","#S#","###"],"key":{"#":"minecraft:stick","S":"minecraft:string"},"result":{"id":"forestry:frame_untreated","count":1}}"#####),
    ("recipe/forestry:glistering_melon_from_honey", r#####"{"type":"minecraft:crafting_shapeless","category":"misc","ingredients":["forestry:honey_drop","forestry:honeydew","minecraft:melon_slice"],"result":{"id":"minecraft:glistering_melon_slice","count":1}}"#####),
    ("recipe/forestry:honey_bottle_from_drops", r#####"{"type":"minecraft:crafting_shapeless","category":"misc","ingredients":["forestry:honey_drop","forestry:honey_drop","forestry:honey_drop","forestry:honey_drop","minecraft:glass_bottle"],"result":{"id":"minecraft:honey_bottle","count":1}}"#####),
    ("recipe/forestry:honey_bottle_from_honey_pot", r#####"{"type":"minecraft:crafting_shapeless","category":"misc","ingredients":["forestry:honey_pot","minecraft:glass_bottle"],"result":{"id":"minecraft:honey_bottle","count":1}}"#####),
    ("recipe/forestry:honey_pot", r#####"{"type":"minecraft:crafting_shaped","category":"misc","pattern":["# #"," X ","# #"],"key":{"#":"forestry:honey_drop","X":"forestry:wax_capsule"},"result":{"id":"forestry:honey_pot","count":1}}"#####),
    ("recipe/forestry:honeycomb_from_beeswax", r#####"{"type":"minecraft:crafting_shapeless","category":"misc","ingredients":["forestry:beeswax","forestry:beeswax"],"result":{"id":"minecraft:honeycomb","count":1}}"#####),
    ("recipe/forestry:honeycomb_from_comb", r#####"{"type":"minecraft:crafting_shapeless","category":"misc","ingredients":["#forestry:combs"],"result":{"id":"minecraft:honeycomb","count":1}}"#####),
    ("recipe/forestry:honeyed_slice", r#####"{"type":"minecraft:crafting_shaped","category":"misc","pattern":["###","#X#","###"],"key":{"#":"forestry:honey_drop","X":"minecraft:bread"},"result":{"id":"forestry:honeyed_slice","count":4}}"#####),
    ("recipe/forestry:impregnated_casing", r#####"{"type":"minecraft:crafting_shaped","category":"misc","pattern":["###","#W#","###"],"key":{"#":"#minecraft:planks","W":"forestry:beeswax"},"result":{"id":"forestry:impregnated_casing","count":1}}"#####),
    ("recipe/forestry:scoop", r#####"{"type":"minecraft:crafting_shaped","category":"misc","pattern":["#X#","###"," # "],"key":{"#":"minecraft:stick","X":"#minecraft:wool"},"result":{"id":"forestry:scoop","count":1}}"#####),
    ("recipe/forestry:slime_ball_from_propolis", r#####"{"type":"minecraft:crafting_shaped","category":"misc","pattern":["#X#","#X#","#X#"],"key":{"#":"forestry:propolis","X":"forestry:pollen_cluster"},"result":{"id":"minecraft:slime_ball","count":1}}"#####),
    ("recipe/forestry:string_from_silk_wisps", r#####"{"type":"minecraft:crafting_shapeless","category":"misc","ingredients":["forestry:silk_wisp","forestry:silk_wisp","forestry:silk_wisp"],"result":{"id":"minecraft:string","count":1}}"#####),
    ("recipe/forestry:torch_from_beeswax", r#####"{"type":"minecraft:crafting_shaped","category":"misc","pattern":[" # "," # "," Y "],"key":{"#":"forestry:beeswax","Y":"minecraft:stick"},"result":{"id":"minecraft:torch","count":3}}"#####),
    ("recipe/forestry:wax_capsule", r#####"{"type":"minecraft:crafting_shaped","category":"misc","pattern":["###"],"key":{"#":"forestry:beeswax"},"result":{"id":"forestry:wax_capsule","count":4}}"#####),
];
