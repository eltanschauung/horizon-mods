// A guest's inventory grid makes that guest's own recipe; the rest as the game does it.
fn character_recipes_guest_grid(game: &mut Game<'_>, conn: u32) -> ::core::ops::ControlFlow<()> {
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
    let Some(g) = game
        .lan
        .as_ref()
        .and_then(|host| host.hub.guest(conn).filter(|g| g.placed))
    else {
        return ::core::ops::ControlFlow::Continue(());
    };
    let uuid = g.uuid;
    let name = g.name.clone();
    let grid: Vec<Option<ItemStack>> = g.craft_grid.iter().take(4).cloned().collect();
    let who = game.character_for(uuid).map(|c| (c.id.clone(), c.race.clone()));
    let character = who.as_ref().map(|w| w.0.as_str());
    let race = who.as_ref().map_or("", |w| w.1.as_str());
    let Some(made) = chosen(game, &grid, 2, &|_| None, character, race) else {
        return ::core::ops::ControlFlow::Continue(());
    };
    let mut result = made.map(|(_, stack)| stack);
    if mod_api::__private::listened(mod_api::HookId::PrepareItemCraft) {
        game.native_prepare_item_craft(uuid, &name, None, &mut result);
    }
    let Some(host) = game.lan.as_mut() else {
        return ::core::ops::ControlFlow::Break(());
    };
    if host
        .hub
        .update_guest(conn, |g| g.craft_result.clone_from(&result))
        .is_none()
    {
        return ::core::ops::ControlFlow::Break(());
    }
    let menu = host
        .menus
        .get_mut(&conn)
        .and_then(|p| p.crafting.inventory.take());
    if let Some(mut menu) = menu {
        menu.set_slot(&game.menu_env(), 0, result);
        if let Some(play) = game.lan.as_mut().and_then(|host| host.menus.get_mut(&conn)) {
            *play.crafting.inventory = Some(menu);
        }
    }
    ::core::ops::ControlFlow::Break(())
}
