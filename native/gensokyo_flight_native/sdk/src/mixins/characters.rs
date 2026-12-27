// Runs with the engine's character sync: tells Gensokyo Flight which character each player is.
fn gensokyo_flight_characters(game: &crate::game::Game<'_>) {
    for uuid in mod_gensokyo_flight_native::characters::wanted() {
        let id = game.character_for(uuid).map(|c| c.id.clone());
        mod_gensokyo_flight_native::characters::set(uuid, id);
    }
}
