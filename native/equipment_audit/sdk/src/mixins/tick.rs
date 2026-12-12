fn audit_tick(game: &Game<'_>) {
    let Some(host) = game.lan.as_ref() else {
        return;
    };

    mod_equipment_audit::retain_online(|conn| host.hub.guest(conn).is_some());
    for g in host.hub.guests.iter() {
        mod_equipment_audit::observe(
            g.conn,
            g.selected,
            g.dead,
            g.inventory
                .iter()
                .chain([&g.offhand, &g.carried])
                .enumerate()
                .filter_map(|(slot, s)| {
                    let s = s.as_ref()?;
                    s.item
                        .ends_with("_spear")
                        .then(|| (slot, s.item.to_string(), s.damage as u32))
                })
                .collect(),
            "tick",
            Some("tick"),
        );
    }
}
