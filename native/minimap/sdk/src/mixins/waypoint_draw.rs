fn handle(
    game: &crate::game::Game<'_>,
    screen: &mod_api::ScreenView<'_>,
    batch: &mut horizon_client::hud::HudBatch,
) {
    if crate::game::minimap_world_map::is_open(game, screen) {
        crate::game::minimap_world_map::draw(game, screen, batch);
    } else {
        crate::game::minimap_waypoints::draw(game, screen, batch);
    }
}
