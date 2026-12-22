// While a level's locator bar is worked out, a Closed 3rd Eye's wearer neither shows on anyone's
// bar nor receives a waypoint: with none to show, their own bar is the experience bar again. The
// tick is worked out with them so, and its packets are the ones sent.
fn eye_locator(
    waypoints: &mut Waypoints,
    players: &[Player],
    away: &[(u128, u32)],
    respawned: &[u128],
    locator_bar: bool,
) -> ::core::ops::ControlFlow<Vec<(u32, C)>> {
    if !players.iter().any(|p| ::mod_thkaguyamod_native::eye::worn_by(p.uuid))
        || !::mod_thkaguyamod_native::eye::start_hiding()
    {
        return ::core::ops::ControlFlow::Continue(());
    }
    let here: Vec<Player> = players
        .iter()
        .map(|p| {
            let mut p = p.clone();
            if ::mod_thkaguyamod_native::eye::worn_by(p.uuid) {
                p.transmit_range = 0.0;
                p.receive_range = 0.0;
            }
            p
        })
        .collect();
    let out = waypoints.tick_level(&here, away, respawned, locator_bar);
    ::mod_thkaguyamod_native::eye::stop_hiding();
    ::core::ops::ControlFlow::Break(out)
}
