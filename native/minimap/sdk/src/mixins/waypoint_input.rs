fn handle(
    game: &crate::game::Game<'_>,
    screen: &mod_api::ScreenView<'_>,
    key: &str,
    modifiers: u32,
    canceled: &mut bool,
) {
    if crate::game::minimap_world_map::is_open(game, screen) {
        crate::game::minimap_world_map::key(game, screen, key, canceled);
    } else {
        crate::game::minimap_waypoints::input(game, screen, key, modifiers, canceled);
    }
}
