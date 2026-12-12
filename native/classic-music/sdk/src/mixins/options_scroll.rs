fn scroll(game: &mut Game<'_>, amount: f32) -> core::ops::ControlFlow<Result<()>> {
    use crate::game::classic_controls as ui;
    if ui::page(game).is_some() {
        if amount != 0. {
            ui::step(game, amount < 0.)
        }
        return core::ops::ControlFlow::Break(Ok(()));
    }
    core::ops::ControlFlow::Continue(())
}
