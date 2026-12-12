fn audit_guest(game: &Game<'_>) {
    let Some(conn) = game.lan_acting else { return };
    mod_equipment_audit::observe(
        conn,
        game.selected,
        game.player
            .as_ref()
            .is_some_and(|p| p.health.dead_or_dying()),
        game.inventory
            .iter()
            .chain([&game.offhand, &game.carried])
            .enumerate()
            .filter_map(|(slot, s)| {
                let s = s.as_ref()?;
                s.item
                    .ends_with("_spear")
                    .then(|| (slot, s.item.to_string(), s.damage as u32))
            })
            .collect(),
        "guest_exit",
        None,
    );
}
