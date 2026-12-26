// A menu is worked on for its player: what its grid makes is chosen by them.
fn crafting_for_menu_player(env: &Env<'_>) {
    ::mod_recipe_switcher::acting(env.player);
}
