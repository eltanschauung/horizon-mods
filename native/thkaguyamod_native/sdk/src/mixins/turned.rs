// The game draws what is named Dinnerbone upside down. While a frame is drawn, so is what Seija
// turned over, and who swims through the ground lies in the swimming pose at the top of it;
// nothing else runs in between, and each is as it was again before it returns.
fn turned(game: &mut crate::game::Game<'_>) -> ::core::ops::ControlFlow<Result<bool>> {
    let ids = ::mod_thkaguyamod_native::seija::seen();
    let swim = ::mod_thkaguyamod_native::dive::swimmers();
    if ids.is_empty() && swim.is_empty() || !::mod_thkaguyamod_native::seija::start_drawing() {
        return ::core::ops::ControlFlow::Continue(());
    }
    let own_id = u32::try_from(game.own_entity_id()).ok();
    let swims = |id: u32| swim.iter().find(|s| s.0 == id).copied();
    let mut swimming = Vec::new();
    if !swim.is_empty() {
        let who: Vec<_> = game.mobs.iter().enumerate().filter_map(|(i, m)| Some((i, swims(m.id)?))).collect();
        for (i, (_, amount, up)) in who {
            let old = game.mobs.update(i, |m| {
                let s = &mut m.extra.swim;
                let old = (s.old, s.amount, s.visually, s.in_water, m.previous, m.position);
                (s.old, s.amount, s.visually, s.in_water) = (amount[0], amount[1], true, false);
                m.previous.y += up[0];
                m.position.y += up[1];
                old
            });
            swimming.push((i, old));
        }
    }
    let mut own_swim = None;
    if let Some((_, amount, up)) = own_id.and_then(swims)
        && let Some(m) = game.player_model.as_mut()
    {
        let s = &mut m.extra.swim;
        own_swim = Some((s.old, s.amount, s.visually, s.in_water, m.previous, m.position));
        (s.old, s.amount, s.visually, s.in_water) = (amount[0], amount[1], true, false);
        m.previous.y += up[0];
        m.position.y += up[1];
    }
    let turned: Vec<usize> = game
        .mobs
        .iter()
        .enumerate()
        .filter(|(_, m)| ids.contains(&m.id))
        .map(|(i, _)| i)
        .collect();
    let mut names = Vec::with_capacity(turned.len());
    for &i in &turned {
        names.push(game.mobs.update(i, |m| m.custom_name.replace("Dinnerbone".into())));
    }
    let own = own_id.is_some_and(|id| ids.contains(&id));
    let mut own_name = None;
    if own && let Some(m) = game.player_model.as_mut() {
        own_name = m.custom_name.replace("Dinnerbone".into());
    }
    let drawn = game.render_frame();
    for (&i, name) in turned.iter().zip(names) {
        game.mobs.update(i, |m| m.custom_name = name);
    }
    if own && let Some(m) = game.player_model.as_mut() {
        m.custom_name = own_name;
    }
    for (i, old) in swimming {
        game.mobs.update(i, |m| {
            let s = &mut m.extra.swim;
            (s.old, s.amount, s.visually, s.in_water, m.previous, m.position) = old;
        });
    }
    if let Some(old) = own_swim
        && let Some(m) = game.player_model.as_mut()
    {
        let s = &mut m.extra.swim;
        (s.old, s.amount, s.visually, s.in_water, m.previous, m.position) = old;
    }
    ::mod_thkaguyamod_native::seija::stop_drawing();
    ::core::ops::ControlFlow::Break(drawn)
}
