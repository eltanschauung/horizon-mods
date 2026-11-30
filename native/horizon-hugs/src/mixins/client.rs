fn predict_hug(game: &Game<'_>, consumed: bool) -> bool {
    if consumed || !game.remote_shift_down() {
        return consumed;
    }
    let Some((index, distance, _)) = game.mob_hit() else {
        return false;
    };
    let mob = &game.mobs[index];
    game.before_block(distance)
        && game
            .remote
            .as_ref()
            .is_some_and(|remote| remote.level_players.contains_key(&(mob.id as i32)))
        && game.player.as_ref().is_some_and(|player| {
            horizon_hugs::within_hug_range(
                [player.position.x, player.position.y, player.position.z],
                [mob.position.x, mob.position.y, mob.position.z],
            )
        })
}
