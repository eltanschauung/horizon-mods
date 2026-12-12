fn key_input(game: &mut Game<'_>, key: KeyCode) -> core::ops::ControlFlow<Result<()>> {
    use crate::game::classic_controls as ui;
    if ui::page(game).is_some() && key != KeyCode::Escape {
        match key {
            KeyCode::ArrowRight | KeyCode::PageDown => ui::step(game, true),
            KeyCode::ArrowLeft | KeyCode::PageUp => ui::step(game, false),
            _ => {}
        }
        return core::ops::ControlFlow::Break(Ok(()));
    }
    core::ops::ControlFlow::Continue(())
}
