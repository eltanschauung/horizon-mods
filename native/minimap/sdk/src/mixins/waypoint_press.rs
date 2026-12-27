fn handle(
    game: &crate::game::Game<'_>,
    screen: &mod_api::ScreenView<'_>,
    button: i32,
    canceled: &mut bool,
) {
    if crate::game::minimap_world_map::is_open(game, screen) {
        crate::game::minimap_world_map::press(game, screen, button, canceled);
    } else {
        crate::game::minimap_waypoints::press(game, screen, button, canceled);
    }
}
