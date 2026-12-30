// Meiling digs with one hand, then the other: the empty hands her game says dig at double speed.
fn both_fists(started: bool, hand: Hand, game: &mut Game<'_>) -> bool {
    if started
        && hand == Hand::Main
        && game.mining.is_some()
        && game.swings_started % 2 == 1
        && game.held().is_none()
        && game.offhand.is_none()
        && game.block_break_speed() >= 2.0
        && let Some(swing) = game.swing.current.as_mut()
    {
        swing.hand = Hand::Off;
    }
    started
}
