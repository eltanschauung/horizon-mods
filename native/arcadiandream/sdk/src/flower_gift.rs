// SPDX-License-Identifier: EUPL-1.2-or-later

use mod_api::{
    AttachmentHolder, AttachmentQueries, AttachmentType, EntityInteractEvent, EntityRef,
    EntityUuid, Holder, Host, HostSide, HostTransaction, ITEM_STACKS, Identifier,
    InteractionResult, ItemPlace, ItemResource, ItemStack, ParticleKey, ParticleOptions, Registrar,
    ServerHost, SoundSource, StackList,
};
use std::{collections::HashMap, sync::OnceLock};

pub const PACIFIED: &str = "lunatic:flower_pacified";
const PACK_PREFIX: &str = "thmobs:fairy_pack/";
const EXPIRY: &str = "lunatic:flower_until/";
const HOLD_TICKS: i64 = 600;

static FLOWER: AttachmentType<StackList<ItemResource>> = AttachmentType {
    namespace: "arcadiandream",
    name: "fairy_flower",
    default: Vec::new,
    codec: Some(ITEM_STACKS),
    copy_on_death: false,
    sync: true,
};

pub fn held(host: &dyn Host, entity: EntityRef) -> Option<ItemStack> {
    let items = host
        .query(&FLOWER)
        .ok()?
        .get(AttachmentHolder::Entity(entity))
        .ok()??;
    let (item, count) = items.first()?.as_ref()?;
    item.to_stack(*count)
}

// A flower's staggered spawn can still have members waiting to emerge.
static PACIFIED_ARRIVALS: AttachmentType<HashMap<String, i64>> = AttachmentType {
    namespace: "arcadiandream",
    name: "pacified_fairy_arrivals",
    default: HashMap::new,
    codec: None,
    copy_on_death: false,
    sync: false,
};
static HEART: OnceLock<ParticleKey> = OnceLock::new();

pub fn register(registrar: &mut dyn Registrar) {
    let _ = HEART.set(registrar.particle_key("minecraft:heart"));
}

pub fn is_pacified(host: &dyn Host, entity: EntityRef) -> bool {
    entity
        .tags(host)
        .is_some_and(|tags| tags.iter().any(|tag| tag == PACIFIED))
}

pub(crate) fn accepts_flowers(kind: &str) -> bool {
    matches!(
        kind,
        "arcadiandream:fairy" | "thmobs:fairy" | "thmobs:woodland_fairy"
    )
}

pub fn interact(side: HostSide<'_>, event: &EntityInteractEvent<'_>) -> Option<InteractionResult> {
    if !accepts_flowers(event.kind) {
        return None;
    }
    let stack = event.stack?;
    let host: &dyn Host = match &side {
        HostSide::Client(host) => *host,
        HostSide::Server(host) => &**host,
    };
    let tags = host.tags();
    if ![
        "minecraft:flowers",
        "minecraft:small_flowers",
        "minecraft:tall_flowers",
        "c:flowers",
    ]
    .into_iter()
    .any(|tag| {
        tags.key(&Identifier::parse(tag).unwrap())
            .and_then(|key| tags.is_in_tag(stack.item(), key))
            == Some(true)
    }) {
        return None;
    }
    let HostSide::Server(host) = side else {
        return Some(InteractionResult::Success);
    };
    let player = host.players().acting_player()?;
    let fairy = host.entity(event.entity as u32)?;
    if host.living(fairy)?.health(host)? <= 0.0 {
        return Some(InteractionResult::Consume);
    }
    let level = fairy.level(host)?;
    let time = level.game_time(host)?;
    let at = fairy.position(host)?;
    if held(host, fairy).is_some() {
        return Some(InteractionResult::Consume);
    }

    let source = ItemPlace::PlayerHand {
        player: player.uuid(),
        hand: event.hand,
    };
    let flower = ItemResource::of(stack);
    let creative = player.has_infinite_materials(host) == Some(true);
    host.transaction(|host, tx| {
        if !creative && source.extract(host, tx, &flower, 1) != 1 {
            return Err(());
        }
        FLOWER
            .set(host, Holder::Entity(fairy.id()), vec![Some((flower, 1))])
            .map_err(|_| ())
    })
    .ok()?;
    pacify(host, fairy);
    fairy.add_tag(
        host,
        &format!("{EXPIRY}{}", time.saturating_add(HOLD_TICKS)),
    );
    level.play_sound(
        host, "minecraft:entity.allay.item_given", at, SoundSource::Master, 1.0, 1.25,
    );
    if let Some(&heart) = HEART.get() {
        level.send_particles(
            host,
            &ParticleOptions::simple(heart),
            None,
            [at[0], at[1] + 1.35, at[2]],
            [0.3, 0.25, 0.3],
            0.02,
            7,
        );
    }
    Some(InteractionResult::Success)
}

fn pacify(host: &mut dyn ServerHost, fairy: EntityRef) {
    fairy.add_tag(host, PACIFIED);
    for uuid in crate::fairies::pack_members(host, fairy) {
        if let Some(member) = host.entity_by_uuid(EntityUuid(uuid)) {
            member.add_tag(host, PACIFIED);
        }
    }
    if let Some(pack) = fairy
        .tags(host)
        .and_then(|tags| tags.into_iter().find(|tag| tag.starts_with(PACK_PREFIX)))
        && let Some(level) = fairy.level(host)
        && let Some(at) = fairy.position(host)
    {
        if let Some(now) = level.game_time(host) {
            let store = host.attachments();
            let mut arrivals = PACIFIED_ARRIVALS
                .get(store, Holder::Level)
                .unwrap_or_default();
            arrivals.retain(|_, until| *until > now);
            arrivals.insert(pack.clone(), now.saturating_add(120));
            let _ = PACIFIED_ARRIVALS.set(store, Holder::Level, arrivals);
        }
        for member in level
            .entities_in(host, at.map(|p| p - 128.0), at.map(|p| p + 128.0))
            .unwrap_or_default()
        {
            if member.tags(host).is_some_and(|tags| tags.contains(&pack)) {
                member.add_tag(host, PACIFIED);
            }
        }
    }
}

pub fn tick(host: &mut dyn ServerHost, entity: EntityRef, kind: &str) {
    if !accepts_flowers(kind) {
        return;
    }
    let Some(tag) = entity
        .tags(host)
        .and_then(|tags| tags.into_iter().find(|tag| tag.starts_with(EXPIRY)))
    else {
        return;
    };
    let Some(time) = entity.level(host).and_then(|level| level.game_time(host)) else {
        return;
    };
    if tag[EXPIRY.len()..]
        .parse::<i64>()
        .is_ok_and(|until| until > time)
    {
        return;
    }
    // Send an explicit empty value so a watching client clears its hand layer.
    if FLOWER
        .set(host, Holder::Entity(entity.id()), Vec::new())
        .is_ok()
    {
        entity.remove_tag(host, &tag);
    }
}
