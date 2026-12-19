// A spell's levels come out of Virtual Experience first, and what it lacks out of experience.
fn magic_pay_vexp(
    game: &mut crate::game::Game<'_>,
    cost: horizon_client::magic::Cost,
) -> ::core::ops::ControlFlow<()> {
    if let horizon_client::magic::Cost::Levels(levels) = cost
        && game.remote.is_none()
    {
        let player = game.native_acting_id();
        let paid = ::mod_kappa_tech::vexp::pay(game, player, levels);
        if paid > 0 {
            if levels > paid {
                game.give_levels(paid - levels);
            }
            return ::core::ops::ControlFlow::Break(());
        }
    }
    ::core::ops::ControlFlow::Continue(())
}
