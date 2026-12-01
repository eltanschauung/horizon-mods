// SPDX-License-Identifier: EUPL-1.2-or-later

use std::collections::BTreeSet;

use mod_api::{
    ActiveEffect, AttachmentType, Holder, LevelRandomHost, LivingDamagePostEvent, LivingRef,
    PlayerRef, ServerHost,
};

pub const EFFECT: &str = "arcadiandream:hourai_elixir";
pub const HEAL_INTERVAL: i32 = 150;
const ICON_TICKS: i64 = 15 * 20;

// Damage hooks can write the level's attachments. The next player tick
// consumes the hit in its own level, so other worlds cannot see it.
static HITS: AttachmentType<BTreeSet<u32>> = AttachmentType {
    namespace: "arcadiandream",
    name: "hourai_hits",
    default: BTreeSet::new,
    codec: None,
    copy_on_death: false,
    sync: false,
};

static ICON_UNTIL: AttachmentType<i64> = AttachmentType {
    namespace: "arcadiandream",
    name: "hourai_icon_until",
    default: || 0,
    codec: None,
    copy_on_death: false,
    sync: false,
};

pub fn effective_doses(host: &mut dyn ServerHost, player: PlayerRef, consumed: u8) -> u8 {
    let entitled =
        host.attachments()
            .holds(Holder::Player(player.uuid()), "lunatic", "hourai_immortal")
            == Ok(true);
    if entitled { 3 } else { consumed }
}

pub fn record_damage(level: &mut dyn LevelRandomHost, event: &LivingDamagePostEvent<'_>) {
    if event.kind != "minecraft:player" || event.container.health_damage() <= 0.0 {
        return;
    }
    let Ok(entity) = u32::try_from(event.entity) else {
        return;
    };
    let store = level.attachments();
    let mut hits = HITS
        .get_existing(store, Holder::Level)
        .ok()
        .flatten()
        .unwrap_or_default();
    if hits.insert(entity) {
        let _ = HITS.set(store, Holder::Level, hits);
    }
}

fn take_hit(host: &mut dyn ServerHost, entity: u32) -> bool {
    let store = host.attachments();
    let Ok(Some(mut hits)) = HITS.get_existing(store, Holder::Level) else {
        return false;
    };
    if !hits.remove(&entity) {
        return false;
    }
    if hits.is_empty() {
        let _ = HITS.remove(store, Holder::Level);
    } else {
        let _ = HITS.set(store, Holder::Level, hits);
    }
    true
}

pub fn sync_effect(host: &mut dyn ServerHost, player: PlayerRef, living: LivingRef, doses: u8) {
    let damaged = take_hit(host, player.entity().id());
    let Some(effect) = host.effect_key(EFFECT) else {
        return;
    };
    let holder = Holder::Player(player.uuid());
    let current = living.effect(host, effect);
    if doses < 3 {
        if current.is_some() {
            living.remove_effect(host, effect);
            let _ = ICON_UNTIL.remove(host, holder);
        }
        return;
    }
    if living.health(host).is_none_or(|health| health <= 0.0) {
        return;
    }
    let Some(now) = player.level(host).and_then(|level| level.game_time(host)) else {
        return;
    };
    let mut until = ICON_UNTIL.get_existing(host, holder).ok().flatten();
    if damaged || (current.is_none() && until.is_none()) {
        let deadline = now.saturating_add(ICON_TICKS);
        let _ = ICON_UNTIL.set(host, holder, deadline);
        until = Some(deadline);
    }
    let visible = until.is_some_and(|deadline| now < deadline);
    if current.as_ref().is_none_or(|instance| {
        instance.duration != -1 || instance.amplifier != 0 || instance.show_icon != visible
    }) {
        living.add_effect(
            host,
            &ActiveEffect::new(effect, -1, 0, true, false, visible),
        );
    }
}
