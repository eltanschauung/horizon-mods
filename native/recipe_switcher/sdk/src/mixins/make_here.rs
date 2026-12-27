// This game's own grid makes the recipe chosen here.
fn make_this_players_choice(game: &Game<'_>) -> ::core::ops::ControlFlow<Option<(String, ItemStack)>> {
    fn chosen_recipe(
        game: &Game<'_>,
        grid: &[Option<ItemStack>],
        n: usize,
        scale: &dyn Fn(i32) -> Option<u8>,
    ) -> Option<Option<(String, ItemStack)>> {
        use horizon_client::crafting::{Recipe, Recipes};
        let recipes = game.recipes();
        let (first_id, first) = recipes
            .find_with(&game.loop_context, grid, n, scale)
            .map(|(id, stack)| (id.to_owned(), stack))?;
        let filled = grid.iter().filter(|s| s.is_some()).count();
        let mut others = Recipes::empty();
        others.crafting = recipes
            .crafting
            .iter()
            .filter(|(id, recipe)| {
                *id != first_id
                    && match recipe {
                        Recipe::Shaped { width, height, cells, .. } => {
                            *width <= n
                                && *height <= n
                                && cells.iter().filter(|c| c.is_some()).count() == filled
                        }
                        Recipe::Shapeless { ingredients, .. } => ingredients.len() == filled,
                        _ => false,
                    }
            })
            .cloned()
            .collect();
        let mut found = Vec::new();
        found.push((first_id, first));
        while found.len() < 8 {
            let Some((id, stack)) = others
                .find_with(&game.loop_context, grid, n, scale)
                .map(|(id, stack)| (id.to_owned(), stack))
            else {
                break;
            };
            others.crafting.retain(|(other, _)| *other != id);
            found.push((id, stack));
        }
        if found.len() < 2 {
            return None;
        }
        let shown = found
            .iter()
            .map(|(id, out)| (id.clone(), out.item.to_string(), out.count))
            .collect();
        let pick = ::mod_recipe_switcher::pick(shown).min(found.len() - 1);
        if pick == 0 {
            return None;
        }
        let (id, out) = found.into_iter().nth(pick)?;
        Some((out.count > 0).then_some((id, out)))
    }
    ::mod_recipe_switcher::acting(None);
    let n = game.craft_size;
    let grid: Vec<Option<ItemStack>> = (0..n * n).map(|i| game.craft_grid[i].clone()).collect();
    let scale = |id: i32| game.maps.data.get(&id).map(|m| m.scale);
    match chosen_recipe(game, &grid, n, &scale) {
        Some(made) => ::core::ops::ControlFlow::Break(made),
        None => ::core::ops::ControlFlow::Continue(()),
    }
}
