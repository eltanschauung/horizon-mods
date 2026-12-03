fn hurt_model_part(
    game: &Game<'_>,
    draw: &mut BlockEntityDraw,
    part: &ModelPart,
    sprite: &str,
    tint: u32,
) -> ::core::ops::ControlFlow<bool> {
    if !mod_thmobs_native::model_hurt() {
        return ::core::ops::ControlFlow::Continue(());
    }
    let Some(sprite) = game.gui.atlas.sprites.get(sprite).copied() else {
        return ::core::ops::ControlFlow::Break(false);
    };
    let start = draw.vertices_mut().len();
    draw_model_part(draw, part, sprite, tint);
    let overlay = horizon_client::overlay::living(0.0, true);
    for vertex in &mut draw.vertices_mut()[start..] {
        vertex.layer = overlay;
    }
    ::core::ops::ControlFlow::Break(true)
}
