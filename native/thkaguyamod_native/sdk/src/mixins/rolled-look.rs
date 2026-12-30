// And her mouse turns the view the way she sees it.
fn rolled_look(game: &mut crate::game::Game<'_>, x: f64, y: f64) -> ::core::ops::ControlFlow<()> {
    if !::mod_thkaguyamod_native::seija::flipped() {
        return ::core::ops::ControlFlow::Continue(());
    }
    game.tutorial.mouse(x, y);
    let zoom = game.zoom_turn_scale();
    game.turn_player(-x * zoom, -y * zoom);
    ::core::ops::ControlFlow::Break(())
}
