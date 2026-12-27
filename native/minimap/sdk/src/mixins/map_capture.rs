// Runs as extras_frame reaches the render-frame event, just after update_minimap queued any
// new minimap image: the world map copies it from there.
fn map_capture(game: &mut crate::game::Game<'_>) {
    crate::game::minimap_world_map::capture(&*game);
}
