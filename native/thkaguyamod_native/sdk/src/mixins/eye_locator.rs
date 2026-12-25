// Change only the current tick's per-level projection, leaving saved ranges intact.
fn eye_locator(mut players: Vec<waypoints::Player>) -> Vec<waypoints::Player> {
    for player in &mut players {
        if ::mod_thkaguyamod_native::eye::worn_by(player.uuid) {
            player.transmit_range = 0.0;
            player.receive_range = 0.0;
        }
    }
    players
}
