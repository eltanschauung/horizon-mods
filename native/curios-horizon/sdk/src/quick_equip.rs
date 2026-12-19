// SPDX-License-Identifier: LGPL-3.0-or-later
use crate::api::{self, ACCESSORIES, Slot};
use mod_api::*;
use std::sync::Arc;

pub const CHANNEL: &str = "curios_horizon:quick_equip";

pub fn register(reg: &mut dyn Registrar) {
    reg.payload_handlers()
        .registrar("1")
        .optional()
        .play_to_server(PayloadId(CHANNEL.into()), Arc::new(QuickEquip));
}

fn source(player: PlayerRef, index: u8) -> ItemPlace {
    ItemPlace::PlayerSlot {
        player: player.uuid(),
        slot: i32::from(index),
    }
}

fn destination(host: &mut dyn Host, player: PlayerRef, stack: &ItemStack) -> Option<Slot> {
    let enabled = api::enabled_slots(host, player)?;
    let tags = host.tags();
    // Only explicit slot tags qualify. A Head item doesn't spill into the generic slot
    // when Head is occupied, and a generic accessory defaults to the Curio slot.
    let wanted = Slot::ALL.into_iter().find(|slot| {
        let id = Identifier::parse(slot.tag()).expect("Curios tag");
        tags.key(&id)
            .and_then(|tag| tags.is_in_tag(stack.item(), tag))
            == Some(true)
    })?;
    // With one Back slot full, a Back item goes to the other.
    Slot::ALL.into_iter().find(|slot| {
        slot.tag() == wanted.tag()
            && slot.enabled(enabled)
            && api::equipped(host, player, *slot).is_none()
    })
}

pub fn can_equip(host: &mut dyn Host, player: PlayerRef, stack: &ItemStack) -> bool {
    destination(host, player, stack).is_some()
}

pub fn equip(host: &mut dyn ServerHost, player: PlayerRef, index: u8) -> bool {
    if index >= 36
        || !matches!(
            player.game_mode(host),
            Some(GameMode::Survival | GameMode::Adventure)
        )
        || player
            .container_menu(host)
            .and_then(|menu| menu.container_id(host))
            .is_some_and(|id| id != 0)
    {
        return false;
    }
    let place = source(player, index);
    let Some(stack) = place.stack(host) else {
        return false;
    };
    let Some(slot) = destination(host, player, &stack).filter(|s| s.enabled(crate::server_mask()))
    else {
        return false;
    };
    let Some(items) = AttachedItems::new(
        &ACCESSORIES,
        Holder::Player(player.uuid()),
        Slot::ALL.len(),
        1,
        |_| true,
    ) else {
        return false;
    };
    let item = ItemResource::of(&stack);
    host.transaction(|host, tx| {
        (place.extract(host, tx, &item, 1) == 1
            && items.insert(host, tx, slot as usize, &item, 1) == 1)
            .then_some(())
            .ok_or(())
    })
    .is_ok()
}

struct QuickEquip;

impl IPayloadHandler for QuickEquip {
    fn handle(
        &self,
        payload: PayloadBytes,
        context: &mut dyn IPayloadContext,
    ) -> Result<(), PayloadHandleError> {
        if let [index @ 0..=35] = payload.0.as_slice() {
            let _ = context.enqueue_work(Arc::new(EquipSlot(*index)));
        }
        Ok(())
    }
}

struct EquipSlot(u8);

impl PayloadWork for EquipSlot {
    fn run(&self, context: &mut dyn IPayloadContext) -> Result<(), String> {
        if let Ok(player) = context.player()
            && let Ok(host) = context.server_host()
        {
            equip(host, player, self.0);
        }
        Ok(())
    }
}
