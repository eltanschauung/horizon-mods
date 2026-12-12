fn draw(game: &mut Game<'_>, batch: &mut HudBatch) -> core::ops::ControlFlow<()> {
    use crate::game::classic_controls as ui;
    if let Some(i) = ui::page(game) {
        ui::controls(game, i, Some(batch));
        return core::ops::ControlFlow::Break(());
    }
    core::ops::ControlFlow::Continue(())
}
