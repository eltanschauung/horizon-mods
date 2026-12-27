fn open_waypoints(game: &mut crate::game::Game<'_>) {
    crate::game::minimap_waypoints::handle_keys(game);
    crate::game::minimap_world_map::tick(game);
}
