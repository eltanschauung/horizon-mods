// An empty left hand shows while it swings: Meiling's second punch. The game never draws one.
fn left_fist(hidden: bool, game: &Game<'_>) -> bool {
    if game.swing.current.is_some_and(|c| c.hand == Hand::Off) { game.own_invisible() } else { hidden }
}
