// Guests whose choice just arrived have their inventory grid made again.
fn remake_chosen_grids(game: &mut Game<'_>) {
    let who = ::mod_recipe_switcher::take_refreshes();
    if who.is_empty() {
        return;
    }
    let conns: Vec<u32> = game
        .lan
        .as_ref()
        .map(|host| host.hub.guests.iter().filter(|g| who.contains(&g.uuid)).map(|g| g.conn).collect())
        .unwrap_or_default();
    for conn in conns {
        game.guest_craft_result(conn);
    }
}
