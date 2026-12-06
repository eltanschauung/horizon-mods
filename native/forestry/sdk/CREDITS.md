# Credits

**Forestry Bees (1.7.10)** is a port to Horizon of the apiculture of **Forestry** for Minecraft
1.7.10 (version 4.2.16.64).

- **Forestry** © 2011–2014 **SirSengir**, with code contributed by CovertJaguar, Player,
  MysteriousAges, Binnie, RichardG, cpw, mistaqur and the other Forestry contributors (see
  Forestry's own CREDITS.txt). Forestry is licensed under the **GNU Lesser General Public License
  v3** (LGPL-3.0); its source is at https://github.com/ForestryMC/ForestryMC (branch `mc-1.7.10`).
- The textures (bees, combs, drops, pollen, propolis, hives, the Apiary, the Bee House, the
  Centrifuge, the frames, the Scoop, the Beealyzer and the screens) are Forestry's own, from the
  4.2.16.64 jar, used as they are: the bees and combs are Forestry's grey layers tinted with each
  species' and comb's colours, as Forestry tinted them in the game.
- The species, alleles, mutations, products, hive drops and centrifuge recipes were read out of
  Forestry's classes (`BeeDefinition`, `BeeBranchDefinition`, `EnumAllele`, `PluginApiculture`,
  `HiveDescription`) by `tools/extract.py`, and the rules of breeding, working, aging and producing
  follow `Bee`, `BeekeepingLogic`, `BeeMutation` and the housing modifiers.
- Names are Forestry's English names (`en_US.lang`).

The port (the Rust code, the build scripts) is by mxpbxb and is likewise LGPL-3.0. The full licence
is in `LICENSE`.
