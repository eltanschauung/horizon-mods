fn audit_packet(game: &Game<'_>, conn: u32, packet: &horizon_protocol::packets::play::Serverbound) {
    use horizon_protocol::packets::play::Serverbound as P;
    let action = match packet {
        P::PlayerAction(a) => match a.action {
            4 | 5 => "drop",
            6 => "release",
            7 => "swap",
            8 => "jab",
            _ => "dig",
        },
        P::UseItem(_) => "use",
        P::UseItemOn(_) => "block",
        P::Attack(_) => "attack",
        P::Interact(_) => "interact",
        P::ContainerClick(_) => "click",
        P::ContainerClose(_) => "close",
        P::SetCarriedItem(_) => "select",
        P::SetCreativeModeSlot(_) => "creative",
        P::ChatCommand(_) | P::ChatCommandSigned(_) => "command",
        P::CustomPayload(_) => "custom",
        _ => "other",
    };

    let Some(host) = game.lan.as_ref() else {
        return;
    };
    if let Some(g) = host.hub.guest(conn) {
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
            "packet",
            Some(action),
        );
    }
}
