// Before the engine's magic each tick: who casts, and an awake heart's spells run longer.
fn flight_spells_pre(game: &mut Game<'_>) {
    use mod_gensokyo_flight_native::spells;
    if game.remote.is_some() || game.player.is_none() {
        return;
    }
    let uuid = game.native_acting_id();
    let awake = spells::caster(uuid);
    let mut longer = Vec::new();
    if let Some(actor) = game.magic.actors.get_mut(&uuid) {
        match actor.active.as_mut() {
            Some(cast) => {
                if let Some(ticks) = spells::cast_longer(uuid, &cast.spell.id, cast.spell.duration_ticks, awake) {
                    cast.spell.duration_ticks = ticks;
                }
            }
            None => spells::cast_over(uuid),
        }
        let running: Vec<String> = actor.effect_spells.keys().cloned().collect();
        for (id, spell) in &actor.effect_spells {
            if let Some(ticks) = spells::effect_longer(uuid, id, spell.duration_ticks, awake) {
                longer.push((spell.effects[1].clone(), ticks));
            }
        }
        spells::effects_now(uuid, &running);
    }
    for (effect, ticks) in longer {
        if let Some(id) = super::potions::mob_effect_id(&effect) {
            let mut e = EffectInstance::new(id, ticks as i32, 0);
            e.visible = false;
            game.add_player_effect(e);
        }
    }
}
