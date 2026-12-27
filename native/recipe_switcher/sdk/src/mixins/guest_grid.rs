// A guest's inventory grid is made again: when they chose another recipe, it makes that one,
// the rest as the game does it.
fn make_the_guests_choice(game: &mut Game<'_>, conn: u32) -> ::core::ops::ControlFlow<()> {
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
    let Some(g) = game
        .lan
        .as_ref()
        .and_then(|host| host.hub.guest(conn).filter(|g| g.placed))
    else {
        return ::core::ops::ControlFlow::Continue(());
    };
    let uuid = g.uuid;
    ::mod_recipe_switcher::acting(Some(uuid));
    let grid: Vec<Option<ItemStack>> = g.craft_grid.iter().take(4).cloned().collect();
    let Some(made) = chosen_recipe(game, &grid, 2, &|_| None) else {
        return ::core::ops::ControlFlow::Continue(());
    };
    let mut result = made.map(|(_, stack)| stack);
    if mod_api::__private::listened(mod_api::HookId::PrepareItemCraft) {
        let name = g.name.clone();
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
