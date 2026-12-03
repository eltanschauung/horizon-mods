fn hurt_model(
    game: &Game<'_>,
    entity: &MobRender<'_>,
    draw: &mut BlockEntityDraw,
    hidden: &mut HiddenParts,
    canceled: &mut bool,
) -> ::core::ops::ControlFlow<()> {
    let hurt = entity.kind.starts_with("thmobs:") && (entity.hurt_time > 0 || entity.death_time > 0);
    if !hurt && !mod_thmobs_native::model_hurt() {
        return ::core::ops::ControlFlow::Continue(());
    }
    mod_thmobs_native::with_hurt_model(hurt, || {
        game.fire_render_living_pre(entity, draw, hidden, canceled);
    });
    ::core::ops::ControlFlow::Break(())
}
