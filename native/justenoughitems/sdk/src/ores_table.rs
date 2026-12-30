// Made by tools/gen_ores.py from the worldgen files of the game and the mods. dimension | blocks | drops | features:
// u(niform), t(riangle) or a big v(ein), lowest and highest y, tries a chunk, size, the mod it needs, the biomes it is only in
pub const TABLE: &str = "\
overworld | minecraft:coal_ore minecraft:deepslate_coal_ore | minecraft:coal | t 0 192 20 17 - -; u 136 319 30 17 - -; u 0 320 0.03125 24 structure_addon -
overworld | minecraft:copper_ore minecraft:deepslate_copper_ore | minecraft:raw_copper | t -16 112 16 10 - -; t -16 112 16 20 - Dripstone_Caves; v 0 49 0 0 - -
overworld | minecraft:diamond_ore minecraft:deepslate_diamond_ore | minecraft:diamond | t -144 16 7 4 - -; t -144 16 4 8 - -; t -144 16 0.1111 12 - -; u -64 -4 2 8 - -
overworld | minecraft:emerald_ore minecraft:deepslate_emerald_ore | minecraft:emerald | t -16 480 100 3 - Mountains; u -16 320 0.03125 24 structure_addon -
overworld | minecraft:gold_ore minecraft:deepslate_gold_ore | minecraft:raw_gold | t -64 32 4 9 - -; u 32 256 50 9 - Badlands; u -64 -48 0.5 9 - -; u -64 32 0.03125 24 structure_addon -
overworld | minecraft:iron_ore minecraft:deepslate_iron_ore | minecraft:raw_iron | t -24 56 10 9 - -; u -64 72 10 4 - -; t 80 384 90 9 - -; u -64 320 0.03125 24 structure_addon -; v -60 -9 0 0 - -
overworld | minecraft:lapis_ore minecraft:deepslate_lapis_ore | minecraft:lapis_lazuli | t -32 32 2 7 - -; u -64 64 4 7 - -; u -64 64 0.03125 24 structure_addon -
overworld | minecraft:redstone_ore minecraft:deepslate_redstone_ore | minecraft:redstone | u -64 15 4 8 - -; t -96 -32 8 8 - -; u -64 16 0.03125 24 structure_addon -
overworld | arcadiandream:dragon_gem_ore arcadiandream:deepslate_dragon_gem_ore | arcadiandream:dragon_gem | t -144 16 4 5 - -
overworld | arcadiandream:hihiirokane_ore arcadiandream:deepslate_hihiirokane_ore | arcadiandream:hihiirokane_chunk | u -64 5 4 3 - -; u -64 5 4 5 - -
overworld | thkaguyamod:gensokium_ore |  | u -64 32 3 4 - -
nether | minecraft:ancient_debris |  | t 8 24 1 3 - -; u 8 119 1 2 - -; u 10 20 0.03125 24 structure_addon -
nether | minecraft:nether_gold_ore | minecraft:gold_nugget | u 10 117 20 10 - Basalt_Deltas; u 10 117 10 10 - -; u 0 128 0.03125 24 structure_addon -
nether | minecraft:nether_quartz_ore | minecraft:quartz | u 10 117 32 14 - Basalt_Deltas; u 10 117 16 14 - -; u 0 128 0.03125 24 structure_addon -
nether | arcadiandream:makaite_ore | arcadiandream:raw_makaite | u 10 117 9 8 - -
nether | thkaguyamod:makaiium_ore |  | u 0 128 8 4 - -
end | arcadiandream:end_stone_dragon_gem_ore | arcadiandream:dragon_gem | u 0 80 3 4 - -
end | thkaguyamod:celestium_ore |  | u 0 128 8 4 - -
";
