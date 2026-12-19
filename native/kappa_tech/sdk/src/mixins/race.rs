// Tells Kappa Tech the race tags of the character the ticked player plays, for their heart.
fn race(game: &mut crate::game::Game<'_>) {
    if game.remote.is_some() {
        return;
    }
    let player = game.native_acting_id();
    let alone = game.lan_acting.is_none();
    let character = game.character_for(player).or_else(|| if alone { game.character.as_ref() } else { None });
    ::mod_kappa_tech::hearts::note_race(player, character.map_or("", |c| c.race.as_str()));
}
