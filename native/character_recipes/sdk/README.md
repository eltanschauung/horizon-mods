# Character Recipes

A Horizon SDK native mod: Lunatic characters get their own, cheaper recipes.

- **Nitori** (`lunatic:kawashiro_nitori`): every Kappa Tech crafting recipe, cheaper. Kappa Tech's own infuser already gives any kappa half the infuse at a quarter less power.
- **Alice** (`lunatic:alice_margatroid`): Alice Dolls' doll recipes and the doll core, cheaper.

## How it works

Each file in `sets/` is one character's set: whom it is for (character ids or race tags), which recipe folders it covers, and its swaps. `tools/gen.py` turns the sets into ordinary crafting recipes, `character_recipes:<set>/<name>`, and into `src/sets.rs`:

- a result that stacks: twice as many from the same grid (up to the stack size);
- any other: the set's swaps (blocks for ingots, string for wool, ...);
- where nothing swaps: one fewer of the ingredient it uses most;
- `"recipes"` in a set holds hand-written recipes by name, which win.

The generator refuses a recipe whose grid is the same as another recipe's.

The mixins in `src/mixins` make each grid's recipe for whoever is crafting (your own inventory and tables, and a LAN or server guest's inventory grid and tables): your own set's recipe when one matches, never another set's.

To add a character: write `sets/<name>.json`, run `python3 tools/gen.py`, `cargo test --lib`, then build with `cargo-horizon-mod horizon-mod build`.

## Limits

- JEI and the recipe book list the set recipes for everyone; only their character can make them.
- Mods' own crafting menus (Kappa Tech's terminal grid) make the solo or LAN host player's recipes: the game's crafting list is kept in that player's order (their set first, other sets last). A LAN guest at such a menu gets the host's pick.
