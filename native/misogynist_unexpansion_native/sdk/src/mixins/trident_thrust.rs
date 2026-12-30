// A trident is thrust like a spear when it strikes: a swing of it that starts is a STAB (kind 2),
// first person, third person and to the players around.
fn trident_thrust(started: bool, hand: Hand, game: &mut Game<'_>) -> bool {
    if started
        && hand == Hand::Main
        && game.held().is_some_and(|s| &*s.item == "minecraft:trident")
        && let Some(swing) = game.swing.current.as_mut()
    {
        swing.animation.kind = 2;
    }
    started
}
