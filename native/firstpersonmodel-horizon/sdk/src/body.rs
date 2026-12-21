// SPDX-License-Identifier: MIT
use super::Game;
use firstpersonmodel_horizon::{self as fpm, view_policy};

pub(in crate::game) fn frame_pre(game: &mut Game<'_>) {
    let (configured_enabled, auto_hide, configured_hands) = fpm::settings();
    let enabled = configured_enabled && game.on(fpm::ID)
        && game.camera_type.is_first_person()
        && !game.spectator()
        && game.sleeping.is_none()
        && game.replay.driver.is_none();

    let hidden = game.player.as_ref().is_none_or(|player| {
        auto_hide && view_policy::hide_body(game.pitch, player.swimming, player.fall_flying)
    });
    let vanilla = if auto_hide { hidden } else { configured_hands };
    let active = enabled
        && !hidden
        && game
            .player
            .as_ref()
            .is_some_and(|player| !player.health.dead_or_dying())
        && game.player_model.is_some()
        && {
            let visible = game.visible_hand_items();
            // Check both the inventory and rendered hands across equip animations.
            let holding_map = game.inventory[game.selected]
                .as_ref()
                .into_iter()
                .chain(game.offhand.as_ref())
                .chain(visible.iter().flatten())
                .any(|stack| view_policy::is_map(&stack.item, stack.data().and_then(|data| data.map_id)));
            !holding_map
                && (vanilla
                    || !visible.iter().flatten().any(|stack| stack.item.as_ref() == "minecraft:spyglass"))
        };

    fpm::prepare_frame(active, vanilla);
}

pub(in crate::game) fn frame_post(_: &mut Game<'_>) {
    fpm::prepare_frame(false, true);
}
