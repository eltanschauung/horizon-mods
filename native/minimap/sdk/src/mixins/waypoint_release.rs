fn handle(
    game: &crate::game::Game<'_>,
    screen: &mod_api::ScreenView<'_>,
    button: i32,
    canceled: &mut bool,
) {
    if crate::game::minimap_world_map::is_open(game, screen) {
        crate::game::minimap_world_map::release(game, screen, canceled);
    } else {
        crate::game::minimap_waypoints::release(game, screen, button, canceled);
    }
}
