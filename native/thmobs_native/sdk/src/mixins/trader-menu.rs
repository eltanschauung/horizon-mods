fn guard_trader_menu(game: &Game<'_>, index: usize) -> ::core::ops::ControlFlow<horizon_client::Result<bool>> {
    if game.mobs[index].kind.id.starts_with("thmobs:") {
        return ::core::ops::ControlFlow::Break(Ok(false));
    }
    ::core::ops::ControlFlow::Continue(())
}
