// A guest's inventory grid is made again: what it makes is chosen by that guest.
fn crafting_for_guest_grid(game: &Game<'_>, conn: u32) {
    let who = game.lan.as_ref().and_then(|host| host.hub.guest(conn)).map(|g| g.uuid);
    ::mod_recipe_switcher::acting(who);
}
