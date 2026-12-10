fn click(game: &mut Game<'_>, right: bool) -> std::ops::ControlFlow<bool> {
    if custom_books::click(game, right) {
        return std::ops::ControlFlow::Break(true);
    }
    std::ops::ControlFlow::Continue(())
}
