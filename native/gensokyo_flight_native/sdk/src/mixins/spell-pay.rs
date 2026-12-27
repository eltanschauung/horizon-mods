// Paying a spell: an awake heart's PE now; its saturation (food once that is gone) is queued for
// the server tick, which holds the real food bar.
fn flight_spell_pay(game: &mut Game<'_>, cost: Cost) -> std::ops::ControlFlow<()> {
    let points = match cost {
        Cost::Levels(n) | Cost::Hunger(n) => n,
    };
    let _ = &game;
    if mod_gensokyo_flight_native::spells::pay(points).is_none() {
        return std::ops::ControlFlow::Continue(());
    }
    std::ops::ControlFlow::Break(())
}
