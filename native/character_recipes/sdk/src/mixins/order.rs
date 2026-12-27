// The game's crafting list in its own player's order: their set's recipes first, other sets' last.
fn character_recipes_order(game: &mut crate::game::Game<'_>) {
    let character = game.character.as_ref().map(|c| c.id.clone());
    let race = game.character.as_ref().map_or_else(String::new, |c| c.race.clone());
    let Some(tables) = game.world_tables.as_mut() else {
        return;
    };
    let list = &mut tables.recipes.crafting;
    if !::mod_character_recipes::needs_order(list.as_ptr() as usize, list.len(), character.as_deref(), &race) {
        return;
    }
    list.sort_by_key(|(id, _)| ::mod_character_recipes::rank(id, character.as_deref(), &race));
    ::mod_character_recipes::ordered(list.as_ptr() as usize, list.len(), character.as_deref(), &race);
}
