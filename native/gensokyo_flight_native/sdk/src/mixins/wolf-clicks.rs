// The game drops attack clicks while an item is in use: behind Momiji's raised Wolf Shield they strike,
// or ram when she sneaks. A block before her is only knocked at, never mined.
fn wolf_shield_clicks(game: &mut Game<'_>) {
    let slot = game.using.map(|(slot, _)| slot);
    for _ in 0..mod_gensokyo_flight_native::wolf::clicks(slot) {
        if mod_gensokyo_flight_native::wolf::rams() || (!game.entity_targeted() && game.pick().is_some()) {
            game.remote_swing_packet();
        } else {
            game.remote_start_attack();
        }
    }
}
