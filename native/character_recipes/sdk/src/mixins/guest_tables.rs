// Each tick, a guest's open crafting table shows that guest's own recipe, which the game made
// again after a click without knowing whose it is.
fn character_recipes_guest_tables(game: &mut Game<'_>) {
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
    let guests: Vec<(u32, u128)> = match game.lan.as_ref() {
        Some(host) => host
            .hub
            .guests
            .iter()
            .filter(|g| g.placed)
            .map(|g| (g.conn, g.uuid))
            .collect(),
        None => return,
    };
    for (conn, uuid) in guests {
        let table: Option<(Option<ItemStack>, Vec<Option<ItemStack>>)> = game
            .lan
            .as_ref()
            .and_then(|host| host.menus.get(&conn))
            .and_then(|p| p.crafting.table.as_ref())
            .map(|(_, _, menu, _)| (menu.slot(0).cloned(), (1..10).map(|s| menu.slot(s).cloned()).collect()));
        let Some((shown, grid)) = table else { continue };
        let who = game.character_for(uuid).map(|c| (c.id.clone(), c.race.clone()));
        let character = who.as_ref().map(|w| w.0.as_str());
        let race = who.as_ref().map_or("", |w| w.1.as_str());
        let Some(made) = chosen(game, &grid, 3, &|_| None, character, race) else { continue };
        let wanted = made.map(|(_, stack)| stack);
        if wanted == shown {
            continue;
        }
        let env_menu = game
            .lan
            .as_mut()
            .and_then(|host| host.menus.get_mut(&conn))
            .and_then(|p| p.crafting.table.take());
        let Some((window, state, mut menu, pos)) = env_menu else { continue };
        menu.set_slot(&game.menu_env(), 0, wanted);
        if let Some(play) = game.lan.as_mut().and_then(|host| host.menus.get_mut(&conn)) {
            *play.crafting.table = Some((window, state, menu, pos));
        }
        game.lan_send_table_content(conn);
    }
}
