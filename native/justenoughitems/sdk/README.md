<p align="center"><picture><source media="(max-width: 700px)" srcset="../.github/releases/justenoughitems/hero-phone.svg"><img src="../.github/releases/justenoughitems/hero.svg" alt="Just Enough Items 1.2.0" width="640"></picture></p>

<p align="center"><a href="https://github.com/DeportedToHell/MCRE-Mods/releases/download/justenoughitems-1.2.0/justenoughitems-1.2.0.hmod"><picture><source media="(max-width: 700px)" srcset="../.github/releases/justenoughitems/download-phone.svg"><img src="../.github/releases/justenoughitems/download.svg" alt="Download justenoughitems-1.2.0.hmod" width="500"></picture></a><br>
<a href="https://playhorizon.dev/mods/justenoughitems"><picture><source media="(max-width: 700px)" srcset="../.github/releases/justenoughitems/catalog-phone.svg"><img src="../.github/releases/justenoughitems/catalog.svg" alt="Horizon catalog" width="500"></picture></a><br>
<a href="https://github.com/DeportedToHell/MCRE-Mods/releases/tag/justenoughitems-1.2.0"><picture><source media="(max-width: 700px)" srcset="../.github/releases/justenoughitems/github-phone.svg"><img src="../.github/releases/justenoughitems/github.svg" alt="Add from GitHub" width="500"></picture></a></p>

<p align="center"><img src="../.github/releases/common/title-features.svg" alt="Features" width="640"></p>

<p align="center">
<img src="../.github/releases/justenoughitems/feat1.svg" alt="Every item beside your inventory" width="315">
<img src="../.github/releases/justenoughitems/feat2.svg" alt=""+" fills the crafting grid" width="315">
<img src="../.github/releases/justenoughitems/feat3.svg" alt="Every recipe, brewing included" width="315">
<img src="../.github/releases/justenoughitems/feat4.svg" alt="JEI’s own config screen" width="315">
</p>

<p align="center"><img src="../.github/releases/common/title-install.svg" alt="How to install" width="640"></p>

<p align="center"><picture><source media="(max-width: 700px)" srcset="../.github/releases/common/steps-phone.svg"><img src="../.github/releases/common/steps.svg" alt="Install from the file: download, put it in horizon-native-mods, Native build > Build" width="640"></picture></p>

<details>
<summary><b>All features in detail · Все возможности подробно</b></summary>

A port of [Just Enough Items (JEI)](https://github.com/mezz/JustEnoughItems) by mezz to
[Horizon](https://github.com/horizon-rust/horizon), the Rust rewrite of Minecraft: Java Edition 26.3,
as a native mod (`.hmod`) on Horizon's mod API. It draws JEI's own interface, with JEI's textures, over the
game's container screens.

### Features

- **Ingredient list** right of every container screen and the creative inventory: every item, with the
  creative inventory's variants (every potion, splash and lingering potion and tipped arrow, every
  enchanted book level, goat horns, rocket flights, ominous bottles), in pages; the mouse wheel or the
  arrows turn them.
- **Search** with JEI's grammar: words (the name, and the tooltip), `"quoted phrases"`, `-exclusions`,
  `a | b` alternatives, `@mod`, `#tag`, `$tooltip`, `&id`.
- **Recipes and uses**: left click (or **R**) shows how an item is made, right click (or **U**) what it is
  used for, over the list, the bookmarks, a recipe's slots or any slot of the screen (with its components:
  a potion's own recipes).
- **Recipes screen** as JEI's: category tabs with their station's icon, catalysts at its left, pages,
  cycling ingredients, a click on the category's name for all its recipes, **Backspace** back, **Esc** or
  **E** to close. Categories, laid out with JEI's own sizes and textures: crafting (shaped and
  shapeless, dyeing, plus JEI's tipped arrows, firework rockets and shield patterns), stonecutting,
  smelting (with the "any fuel" slot), smoking, blasting, campfire cooking, fuel for each furnace, brewing
  (the game's own brewing table, with its steps from a water bottle), anvil (repairs and every enchanted
  book, with their cost), grindstone (repairs and disenchanting, with the experience back), smithing
  (upgrades and every armour trim, base, material and result going together), composting.
- **Other mods' recipes**: a mod hands JEI its recipe categories (the "horizon recipe categories v1" JSON
  below, which REI and EMI for Horizon read too) and gets its own tabs, with its stations (U on a station
  shows all its recipes); a recipe shows its inputs, an arrow and its outputs, with the chance under an
  output that doesn't always come, then the mod's notes. R and U find them like vanilla's, and a mod's own
  screen (a guide book) can ask JEI to show an item's recipes or uses: JEI opens them over the inventory and
  **Esc** goes back to that screen.
- **Every mod's recipes, with no plugin**: a recipe type no mod describes (a content mod's, a machine's)
  gets its own tab, read from the recipe files: ingredients (a crafting pattern of any width, tags, exact
  stacks with components), an arrow, results with their chances and amounts (also ranges and several
  results), fluids as their buckets with "Water: 250 mB" lines, time, experience and energy. Whatever can't
  be read is named in a line, never hidden. The tab's name comes from the type's lang key or its id
  ("Grinding"), its station from an item with the type's id. A world's data packs show on any Horizon
  server with JEI: the server sends every recipe type to Horizon clients. Every item of every mod is in
  the list with its mod's name, and `@mod` finds them.
- **"+" moves a recipe** into the crafting grid (inventory or crafting table); with Shift, as many as the
  items allow. It moves the items with ordinary slot clicks, so it works on any server, and tells you when
  items are missing.
- **Bookmarks** left of the screen: **A** over an item adds or removes it; kept in
  `config/justenoughitems/bookmarks.txt` (the bookmarks of 1.1.x stay).
- **Cheat mode** (Ctrl+click on the config button, or its key): a click on the list gives the item (a
  stack, or one with the right button); in creative as the creative inventory does, elsewhere with
  `/give`.
- **Ctrl+O** hides or shows the overlays, **Ctrl+F** selects the search bar, **Page Up / Page Down** turn
  pages. Every key can be changed in Options > Controls.
- The mod's name at the foot of JEI's item tooltips, blue and italic, as JEI adds it.
- The overlays keep clear of the recipe book, the creative tabs, the inventory's effects and whatever
  other mods report beside the window.
- **JEI's config screen** (MezzConfig GUI's, as JEI 26.3 opens it), from the config button, from Mod
  Menu's Configure and from Options > Mods > Just Enough Items > Config > "JEI Config: Open...": the
  category tree, search, check boxes and drop-down lists with reset buttons, Undo, the info panel; the
  window and the category column resize. The simple switches are on that settings page too.
- English and Russian.

Turn other recipe viewers (REI, EMI) off while this one is on: they use the same place on screen.

</details>

<details>
<summary><b>Install by hand and source code · Установка вручную и исходный код</b></summary>

### Install

From the launcher: Mods, find **Just Enough Items**, Install. By hand: put `justenoughitems-<version>.hmod`
in the instance's `horizon-mods/` folder (Mods > Open Mods Folder); the launcher builds it for your Horizon.

Native mods run with your rights and are not sandboxed: install only code you trust.

### For mod authors: recipe categories

JEI has two public functions for other mods. Declare it as an optional dependency, so your mod works
without it, and call it under `if_installed!`:

```toml
[dependencies]
justenoughitems = { version = "^1.2", optional = true }
```

```rust
let categories = mod_api::serde_json::json!({ "categories": [ {
    "id": "mymod:crushing",                  // your recipe type (or any id of yours)
    "title": "Crushing", "subtitle": "",     // in the game's language
    "icon": "mymod:crusher",                 // "/give" syntax, or {"item": .., "count": n}
    "catalysts": ["mymod:crusher"],          // the stations
    "recipes": [ {
        "id": "mymod:crushing/iron",
        "inputs": [["minecraft:iron_ore", "minecraft:deepslate_iron_ore"], ["#minecraft:coals"]],
        "outputs": [ {"item": "minecraft:raw_iron", "count": 2},
                     {"item": "minecraft:gravel", "chance": 0.25, "notes": ["Sometimes"]} ],
        "notes": ["Time: 5 s"]
    } ]
} ] });
mod_api::if_installed!(host, justenoughitems, {
    justenoughitems::recipe_categories("mymod", &categories); // again whenever they change
});
// From your own screen (a guide book): JEI shows the item over the inventory, Esc comes back.
mod_api::if_installed!(host, justenoughitems, {
    justenoughitems::show_recipes("minecraft:chest", false); // true: its uses
});
```

Each input slot is a list of stacks, any one of which fits (`#tag` for a tag); an output may have a
`chance` (0 to 1), a `min`/`max` count range and its own `notes`; `width` (over 3) lays the inputs out as a
crafting pattern. Unknown fields are ignored. REI and EMI for Horizon take the same JSON through their own
`recipe_categories`, so hand the same value to each viewer installed.

A recipe type you declare (`register_recipe_type`) that you hand no category for is shown anyway, read from
its JSON, once the client has its recipes: push the type in your `datapack_sync` hook
(`event.recipe_types.push("mymod:crushing".into())`) so the server sends them; Horizon's API lists no
recipe type a mod declares by itself.

### Source layout

```
horizon-mod.toml     the manifest (id, version, pinned Horizon build, Mod Menu's properties)
Cargo.toml           the crate: horizon-mod-api only
src/lib.rs           the hooks and the public functions for other mods
src/runtime.rs       search, lists, recipe lookups, settings, labels: no game types (cargo test)
src/data.rs          the game's items and recipes read into that model
src/fallback.rs      a recipe type no mod describes, read from its JSON
src/api.rs           the "horizon recipe categories v1" JSON other mods hand over
src/stacks.rs        stacks as /give writes them, through the game's SNBT reader
src/glue.rs          the state, the mouse and keys, giving items, "+"
src/view.rs, gfx.rs  drawing
src/config.rs        JEI's config screen (MezzConfig GUI's); options.rs: where it opens
src/sprites.rs       the textures' names and sizes (made by tools/sprites.mjs)
assets/justenoughitems/  JEI's and MezzConfig GUI's textures, lang files
tools/sprites.mjs    copies the textures from JEI and MezzConfig GUI checkouts
```

Build with `cargo horizon-mod build`; tests: `cargo test` (Rust 1.99.1, edition 2024).

</details>

<p align="center"><a href="https://github.com/DeportedToHell/MCRE-Mods/tree/main/justenoughitems"><picture><source media="(max-width: 700px)" srcset="../.github/releases/common/code-phone.svg"><img src="../.github/releases/common/code.svg" alt="Source code" width="245"></picture></a> <a href="https://github.com/DeportedToHell/MCRE-Mods/issues/new?template=bug-just-enough-items.yml"><picture><source media="(max-width: 700px)" srcset="../.github/releases/common/bug-phone.svg"><img src="../.github/releases/common/bug.svg" alt="Report a bug" width="245"></picture></a></p>

## Licence and credits

MIT, as the original ([LICENSE](LICENSE), [NOTICE](NOTICE)).

- Just Enough Items: Copyright (c) 2014-2015 mezz, https://github.com/mezz/JustEnoughItems
- MezzConfig GUI (JEI's config screen): mezz, https://github.com/mezz/MezzConfigGui, MIT
- The GUI textures are JEI's and MezzConfig GUI's own.

This port rewrites JEI in Rust for Horizon's mod API. Changes from the original: other mods hand JEI their
categories as JSON instead of a Java plugin API; settings also on Horizon's mod settings page; the `&`
search prefix on; colour (`^`) and creative tab (`%`) search (Horizon's API doesn't tell a mod what the
creative tabs hold) and the item-hiding edit mode not ported. Not affiliated with mezz, Mojang or Microsoft.

---

**По-русски.** Порт JEI для Horizon на новом API модов: список всех предметов справа от инвентаря с поиском,
рецепты (левый клик или R) и применение (правый клик или U), окно рецептов как в JEI (крафт, печи, топливо,
варка, наковальня, точило, кузнечный стол с отделкой брони, компостер), рецепты других модов (мод передаёт
JEI свои категории) и рецепты любых модов — даже без поддержки со стороны мода, перенос рецепта в сетку
крафта кнопкой «+», закладки (A), режим жульничества, экран настроек JEI. Настройки: кнопка с ключом рядом
со строкой поиска, Mod Menu > Configure или Настройки > Моды > Just Enough Items.
