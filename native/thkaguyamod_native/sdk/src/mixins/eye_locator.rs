// The locator bar leaves out whoever wears a carved pumpkin. While it is worked out, so do the 3rd
// Eye's wearers; nothing else runs in between, and their own headwear is back before it returns.
fn eye_locator(game: &mut crate::game::Game<'_>) -> ::core::ops::ControlFlow<()> {
    if !::mod_thkaguyamod_native::eye::start_hiding() {
        return ::core::ops::ControlFlow::Continue(());
    }
    let mut worn = Vec::new();
    if let Some(host) = game.lan.as_mut() {
        let wearers: Vec<usize> = host
            .hub
            .guests
            .iter()
            .enumerate()
            .filter(|(_, g)| ::mod_thkaguyamod_native::eye::worn_by(g.uuid))
            .map(|(i, _)| i)
            .collect();
        for i in wearers {
            let pumpkin = ItemStack::new("minecraft:carved_pumpkin", 1);
            worn.push((i, host.hub.guests.update(i, |g| g.armor[0].replace(pumpkin))));
        }
    }
    game.lan_update_waypoints();
    if let Some(host) = game.lan.as_mut() {
        for (i, head) in worn {
            host.hub.guests.update(i, |g| g.armor[0] = head);
        }
    }
    ::mod_thkaguyamod_native::eye::stop_hiding();
    ::core::ops::ControlFlow::Break(())
}
