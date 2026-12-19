// A broom whose rider has no experience left flies on their Virtual Experience: an unseen speck of
// the bar stands in for it, so the game does not stall the broom.
fn broom_spark(game: &mut crate::game::Game<'_>) {
    if game.remote.is_none()
        && game.experience.level == 0
        && game.experience.progress <= 0.0
        && ::mod_kappa_tech::vexp::known(game.native_acting_id()) > 0
    {
        game.experience.progress = 1e-9;
    }
}
