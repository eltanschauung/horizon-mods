// A spell's price: an awake heart pays PE and saturation, a fifth less, in place of the engine's.
fn flight_spell_price(game: &Game<'_>, spell: &Spell) -> std::ops::ControlFlow<Option<String>> {
    if spell.kind == Kind::BatCancel {
        return std::ops::ControlFlow::Continue(());
    }
    if spell.kind == Kind::Giant && mod_gensokyo_flight_native::spells::caster_flying() {
        return std::ops::ControlFlow::Break(Some("You can't do that while flying".into()));
    }
    if spell.kind == Kind::Giant && mod_gensokyo_flight_native::spells::caster_lacks_level() {
        return std::ops::ControlFlow::Break(Some("Needs a level of experience, or 2 of VEXP".into()));
    }
    let points = match spell.price() {
        Cost::Levels(n) | Cost::Hunger(n) => n,
    };
    let Some(body) = game.player.as_ref() else {
        return std::ops::ControlFlow::Continue(());
    };
    match mod_gensokyo_flight_native::spells::check(points, body.health.food.food, body.health.food.saturation) {
        Some(answer) => std::ops::ControlFlow::Break(answer),
        None => std::ops::ControlFlow::Continue(()),
    }
}
