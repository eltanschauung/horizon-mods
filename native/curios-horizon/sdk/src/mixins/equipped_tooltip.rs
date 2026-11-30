fn equipped_tooltip(game: &mut Game<'_>, batch: &mut HudBatch) {
    if game.magic_page_open() {
        return;
    }
    let Some(screen) = game.screen_render_view(batch) else {
        return;
    };
    let Some(stack) = mod_curios_horizon::inline_hovered_stack(game, &screen) else {
        return;
    };
    let [x, y] = screen.mouse;
    let Ok(stack) = crate::game::api_values::stack_value(&stack) else {
        return;
    };
    if game.tooltip_with_carried(&stack) {
        // Leave room for the tooltip frame, including when the slot is beside a screen edge.
        let _width =
            mod_curios_horizon::InlineTooltipWidth::limit((batch.width as i32 - 16).max(1));
        game.draw_stack_tooltip(batch, &stack, x, y);
    }
}
