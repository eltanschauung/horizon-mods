// A minimap leaves out invisible players. While the HUD's extras are drawn, so it does a Closed
// 3rd Eye's wearers; nothing else runs in between, and they are as they were before it returns.
fn eye_minimap(
    game: &mut crate::game::Game<'_>,
    batch: &mut HudBatch,
    corners: &mut Corners,
) -> ::core::ops::ControlFlow<()> {
    let ids = ::mod_thkaguyamod_native::eye::untagged_ids();
    if ids.is_empty() {
        return ::core::ops::ControlFlow::Continue(());
    }
    let hidden: Vec<usize> = game
        .mobs
        .iter()
        .enumerate()
        .filter(|(_, m)| !m.invisible && ids.contains(&m.id))
        .map(|(i, _)| i)
        .collect();
    if hidden.is_empty() || !::mod_thkaguyamod_native::eye::start_unmapping() {
        return ::core::ops::ControlFlow::Continue(());
    }
    for &i in &hidden {
        game.mobs.update(i, |m| m.invisible = true);
    }
    game.draw_extras(batch, corners);
    for &i in &hidden {
        game.mobs.update(i, |m| m.invisible = false);
    }
    ::mod_thkaguyamod_native::eye::stop_unmapping();
    ::core::ops::ControlFlow::Break(())
}
