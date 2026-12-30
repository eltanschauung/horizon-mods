// Whose steps the server is about to walk again, and behind what. It asks for that first of all, once.
fn wolf_shield_replayed(game: &mut Game<'_>, conn: u32) {
    let using = game.lan.as_ref().filter(|host| host.hub.recording()).and_then(|host| {
        let (slot, _) = host.play.get(&conn).and_then(|play| play.using())?;
        Some((host.hub.guest(conn)?.uuid, slot))
    });
    mod_gensokyo_flight_native::wolf::replays(using);
}
