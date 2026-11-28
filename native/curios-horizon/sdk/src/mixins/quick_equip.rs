// SPDX-License-Identifier: LGPL-3.0-or-later
fn quick_equip(
    game: &mut Game<'_>,
    ops: &[(Option<usize>, i32, horizon_client::menu::Input)],
) -> std::ops::ControlFlow<bool> {
    use mod_curios_horizon::quick_equip;
    if game.screen != Screen::Inventory || game.creative || game.spectator() {
        return std::ops::ControlFlow::Continue(());
    }
    let [(Some(index @ 0..=35), _, horizon_client::menu::Input::QuickMove)] = ops else {
        return std::ops::ControlFlow::Continue(());
    };
    let index = *index as u8;
    let equipped = if game.remote.is_some() {
        game.local_player().is_some_and(|player| {
            game.inventory
                .get(usize::from(index))
                .and_then(Option::as_ref)
                .and_then(|stack| stack.try_into_api().ok())
                .is_some_and(|stack| quick_equip::can_equip(game, player, &stack))
                && game
                    .send_payload_to_server(
                        &mod_api::PayloadId(quick_equip::CHANNEL.into()),
                        mod_api::PayloadBytes(vec![index]),
                    )
                    .is_ok()
        })
    } else {
        let uuid = game.native_acting_id();
        game.player(uuid)
            .is_some_and(|player| quick_equip::equip(game, player, index))
    };
    if equipped {
        std::ops::ControlFlow::Break(true)
    } else {
        std::ops::ControlFlow::Continue(())
    }
}
