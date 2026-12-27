// This game's own grid (the inventory's, or a crafting table's) makes its player's own recipe.
fn character_recipes_own_grid(game: &Game<'_>) -> ::core::ops::ControlFlow<Option<(String, ItemStack)>> {
    fn chosen(
        game: &Game<'_>,
        grid: &[Option<ItemStack>],
        n: usize,
        scale: &dyn Fn(i32) -> Option<u8>,
        character: Option<&str>,
        race: &str,
    ) -> Option<Option<(String, ItemStack)>> {
        use horizon_client::crafting::{Recipe, Recipes};
        let filled = grid.iter().filter(|s| s.is_some()).count();
        if filled == 0 {
            return None;
        }
        let recipes = game.recipes();
        // One of the player's own set recipes first.
        let mut mine = Recipes::empty();
        mine.crafting = recipes
            .crafting
            .iter()
            .filter(|(id, _)| {
                ::mod_character_recipes::is_set_recipe(id)
                    && ::mod_character_recipes::mine(id, character, race)
            })
            .cloned()
            .collect();
        if !mine.crafting.is_empty()
            && let Some((id, stack)) = mine
                .find_with(&game.loop_context, grid, n, scale)
                .map(|(id, stack)| (id.to_owned(), stack))
        {
            return Some((stack.count > 0).then_some((id, stack)));
        }
        // The game's own pick, unless it is another set's recipe.
        let theirs = recipes
            .find_with(&game.loop_context, grid, n, scale)
            .is_some_and(|(id, _)| ::mod_character_recipes::is_set_recipe(id));
        if !theirs {
            return None;
        }
        let mut others = Recipes::empty();
        others.crafting = recipes
            .crafting
            .iter()
            .filter(|(id, recipe)| {
                !::mod_character_recipes::is_set_recipe(id)
                    && match recipe {
                        Recipe::Shaped { width, height, cells, .. } => {
                            *width <= n
                                && *height <= n
                                && cells.iter().filter(|c| c.is_some()).count() == filled
                        }
                        Recipe::Shapeless { ingredients, .. } => ingredients.len() == filled,
                        _ => true,
                    }
            })
            .cloned()
            .collect();
        Some(
            others
                .find_with(&game.loop_context, grid, n, scale)
                .map(|(id, stack)| (id.to_owned(), stack))
                .filter(|(_, stack)| stack.count > 0),
        )
    }
    let who = game.character.as_ref();
    let character = who.map(|c| c.id.as_str());
    let race = who.map_or("", |c| c.race.as_str());
    let n = game.craft_size;
    let grid: Vec<Option<ItemStack>> = (0..n * n).map(|i| game.craft_grid[i].clone()).collect();
    let scale = |id: i32| game.maps.data.get(&id).map(|m| m.scale);
    match chosen(game, &grid, n, &scale, character, race) {
        Some(made) => ::core::ops::ControlFlow::Break(made),
        None => ::core::ops::ControlFlow::Continue(()),
    }
}
