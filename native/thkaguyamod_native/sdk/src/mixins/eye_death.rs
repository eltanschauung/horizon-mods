// Just before a death is told: a 3rd Eye's wearer is on a team whose deaths nobody hears of. Their
// own death screen still says how they died.
fn eye_death(game: &mut crate::game::Game<'_>, player: u128) {
    use horizon_client::scoreboard::Visibility;
    if !::mod_thkaguyamod_native::eye::worn_by(player) {
        return;
    }
    let Some(name) = game.lan.as_ref().and_then(|host| {
        host.hub.guests.iter().find(|g| g.uuid == player).map(|g| g.name.clone())
    }) else {
        return;
    };
    let board = &mut game.score.board;
    let team = board.players_team(&name).map(|t| {
        let was = Visibility::ALL.iter().position(|v| *v == t.death_message_visibility).unwrap_or(0);
        (t.name.clone(), was)
    });
    match &team {
        Some((team, _)) => {
            if let Some(team) = board.team_mut(team) {
                team.death_message_visibility = Visibility::Never;
            }
        }
        None => {
            let unseen = ::mod_thkaguyamod_native::eye::UNSEEN;
            board.add_team(unseen).death_message_visibility = Visibility::Never;
            board.add_to_team(&name, unseen);
        }
    }
    ::mod_thkaguyamod_native::eye::hold(::mod_thkaguyamod_native::eye::Held { player: name, team });
}
