fn mouse(game: &mut Game<'_>, pressed: bool, right: bool) -> core::ops::ControlFlow<Result<()>> {
    use crate::game::classic_controls as ui;
    if let Some(i) = ui::page(game) {
        return core::ops::ControlFlow::Break(if pressed && !right {
            ui::click(game, i)
        } else {
            Ok(())
        });
    }
    core::ops::ControlFlow::Continue(())
}
