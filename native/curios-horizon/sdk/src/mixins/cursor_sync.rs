fn sync_committed_cursor(game: &mut Game<'_>, level: &Level) {
    // ItemPlace::PlayerCursor writes participant state transactionally. This
    // SDK revision only sends cursor packets for vanilla menu click handlers.
    let Some(host) = game.lan.as_mut() else {
        return;
    };
    for (&uuid, before) in &level.players {
        let Some(guest) = host.hub.holder_guest(uuid, game.dim.id()) else {
            continue;
        };
        let conn = guest.conn;
        let carried = if game.lan_acting == Some(conn) {
            &game.carried
        } else {
            &guest.carried
        };
        if *carried != before.carried {
            let item = host.hub.stack(&carried.clone());
            if let Some(guest) = host.hub.guest(conn) {
                guest.send(
                    &horizon_protocol::packets::play::Clientbound::SetCursorItem(
                        horizon_protocol::packets::play::SetCursorItem { item },
                    ),
                );
            }
        }
    }
}
