// On a server the server makes the result; the grid is looked up here too, only so the buttons show.
fn look_up_for_buttons(game: &Game<'_>) {
    if game.remote.is_some() {
        let _ = game.craft_recipe();
    }
}
