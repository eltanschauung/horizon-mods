// The same on a dedicated server, which never runs the client's character sync (`characters.rs`).
fn gensokyo_flight_characters_server(game: &crate::game::Game<'_>) {
    if game.options.dedicated.is_none() {
        return;
    }
    for uuid in mod_gensokyo_flight_native::characters::wanted() {
        let id = game.character_for(uuid).map(|c| c.id.clone());
        mod_gensokyo_flight_native::characters::set(uuid, id);
    }
}
