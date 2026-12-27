fn handle(
    game: &crate::game::Game<'_>,
    screen: &mod_api::ScreenView<'_>,
    scroll: [f64; 2],
    canceled: &mut bool,
) {
    if crate::game::minimap_world_map::is_open(game, screen) {
        crate::game::minimap_world_map::wheel(game, screen, scroll, canceled);
    } else {
        crate::game::minimap_waypoints::swallow(game, screen, canceled);
    }
}
