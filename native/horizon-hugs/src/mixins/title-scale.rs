fn scale_hug_title(
    mut draws: Vec<hud_layout::GuiDraw>,
    game: &Game<'_>,
    batch: &HudBatch,
) -> Vec<hud_layout::GuiDraw> {
    let Some(title) = &game.titles.title else {
        return draws;
    };
    if title.component_view()["insertion"].as_str()
        != Some(crate::game::horizon_hug_feedback::TITLE_MARKER)
    {
        return draws;
    }

    // The title's scale follows the translation to the center of the screen.
    if let Some(hud_layout::GuiDraw::Push(ops)) = draws.get_mut(1)
        && let [hud_layout::PoseOp::Scale(x, y)] = ops.as_mut_slice()
    {
        let text_width = hud_layout::width(&game.gui.atlas.font, &title.resolve_legacy());
        let available = (batch.width as i32 - 16).max(1) as f32;
        let scale = (available / (text_width + 4) as f32).min(*x * 0.5);
        *x = scale;
        *y = scale;
    }
    draws
}
