fn drag(game: &mut Game<'_>) -> core::ops::ControlFlow<Result<()>> {
    if crate::game::classic_controls::page(game).is_some() {
        return core::ops::ControlFlow::Break(Ok(()));
    }
    core::ops::ControlFlow::Continue(())
}
