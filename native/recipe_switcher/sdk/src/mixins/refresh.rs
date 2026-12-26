// Each tick, the grids of guests who chose recipes make their choices: the inventory grid, and an
// open crafting table, whose result the game made again after a click.
fn make_guests_choices(game: &mut Game<'_>) {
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
    let refreshed = ::mod_recipe_switcher::take_refreshes();
    let guests: Vec<(u32, u128, Option<ItemStack>, Vec<Option<ItemStack>>)> = match game.lan.as_ref() {
        Some(host) => host
            .hub
            .guests
            .iter()
            .filter(|g| g.placed && ::mod_recipe_switcher::has_choices(g.uuid))
            .map(|g| (g.conn, g.uuid, g.craft_result.clone(), g.craft_grid.iter().take(4).cloned().collect()))
            .collect(),
        None => return,
    };
    for (conn, uuid, shown, grid) in guests {
        let again = refreshed.contains(&uuid);
        ::mod_recipe_switcher::acting(Some(uuid));
        let wanted = chosen_recipe(game, &grid, 2, &|_| None);
        if again || wanted.as_ref().is_some_and(|w| w.as_ref().map(|(_, s)| s) != shown.as_ref()) {
            game.guest_craft_result(conn);
        }
        let table: Option<(Option<ItemStack>, Vec<Option<ItemStack>>)> = game
            .lan
            .as_ref()
            .and_then(|host| host.menus.get(&conn))
            .and_then(|p| p.crafting.table.as_ref())
            .map(|(_, _, menu, _)| (menu.slot(0).cloned(), (1..10).map(|s| menu.slot(s).cloned()).collect()));
        let Some((shown, grid)) = table else { continue };
        ::mod_recipe_switcher::acting(Some(uuid));
        let wanted = match chosen_recipe(game, &grid, 3, &|_| None) {
            Some(made) => made.map(|(_, stack)| stack),
            None if again => game
                .recipes()
                .find_with(&game.loop_context, &grid, 3, &|_| None)
                .map(|(_, stack)| stack)
                .filter(|s| s.count > 0),
            None => continue,
        };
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
    ::mod_recipe_switcher::acting(None);
}
