fn hurt_glows(game: &Game<'_>) {
    mod_thmobs_native::extract_hurt_glows(game.mobs.iter().filter_map(|mob| {
        (mob.hurt_time > 0).then_some((&*mob.kind.id, mob.id))
    }));
}
