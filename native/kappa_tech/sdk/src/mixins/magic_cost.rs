// A spell may be cast when Virtual Experience covers the levels its caster lacks.
fn magic_cost(
    game: &crate::game::Game<'_>,
    spell: &horizon_client::magic::Spell,
) -> ::core::ops::ControlFlow<Option<String>> {
    if let horizon_client::magic::Cost::Levels(levels) = spell.price()
        && game.remote.is_none()
        && game.experience.level < levels
    {
        let tenths = ::mod_kappa_tech::vexp::known(game.native_acting_id());
        if game.experience.level + ::mod_kappa_tech::vexp::covers(tenths, levels) >= levels {
            return ::core::ops::ControlFlow::Break(None);
        }
    }
    ::core::ops::ControlFlow::Continue(())
}
