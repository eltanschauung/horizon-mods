// A broom's tenth of a level comes out of Virtual Experience while there is any.
fn broom_pay(game: &mut crate::game::Game<'_>) -> ::core::ops::ControlFlow<bool> {
    let player = game.native_acting_id();
    if game.remote.is_some() || !::mod_kappa_tech::vexp::take(game, player, 1) {
        return ::core::ops::ControlFlow::Continue(());
    }
    let bare = game.experience.level == 0 && game.experience.progress < 1e-6;
    let spent = bare && ::mod_kappa_tech::vexp::known(player) == 0;
    if spent {
        game.experience.progress = 0.0;
    }
    ::core::ops::ControlFlow::Break(spent)
}
