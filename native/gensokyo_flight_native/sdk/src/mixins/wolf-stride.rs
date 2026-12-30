// An awake heart carries the Wolf Shield's weight: no slower behind it, though it still stops a sprint.
fn wolf_shield_stride(value: (), game: &mut Game<'_>) {
    if game.using.is_some_and(|(slot, _)| mod_gensokyo_flight_native::wolf::weightless(slot))
        && let Some(player) = game.player.as_mut()
    {
        player.item_use_speed = None;
    }
    value
}
