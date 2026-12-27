fn handle(
    game: &crate::game::Game<'_>,
    screen: &mod_api::ScreenView<'_>,
    button: i32,
    delta: [f32; 2],
    canceled: &mut bool,
) {
    if crate::game::minimap_world_map::is_open(game, screen) {
        crate::game::minimap_world_map::drag(game, screen, button, delta, canceled);
    } else {
        crate::game::minimap_waypoints::drag(game, screen, button, canceled);
    }
}
