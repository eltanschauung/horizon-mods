// The death has been told: the wearer's team is as it was.
fn eye_after(game: &mut crate::game::Game<'_>) {
    let Some(held) = ::mod_thkaguyamod_native::eye::release() else {
        return;
    };
    let board = &mut game.score.board;
    match held.team {
        Some((team, was)) => {
            if let (Some(team), Some(was)) = (
                board.team_mut(&team),
                horizon_client::scoreboard::Visibility::ALL.get(was),
            ) {
                team.death_message_visibility = *was;
            }
        }
        None => board.remove_team(::mod_thkaguyamod_native::eye::UNSEEN),
    }
}
