//! Nitori's Hand Charge (Lunatic's spell, which puts [`TAG`] on her): each second it runs, what she
//! holds is filled with FE for PE and VEXP both. It stops by itself with the item full, nothing to
//! pay with, or nothing to fill, and when it is cast again.

use std::sync::atomic::{AtomicU32, Ordering};

use mod_api::{Hand, HostTransaction, ItemPlace, ItemResource, ServerHost, Text};

use crate::sdk::{Caster, SpellHost};

/// Lunatic names it too, to turn it off.
const TAG: &str = "thkaguyamod.nitori_charge";
/// A second of it: the FE, and the PE and tenths of a VEXP level for it. A VEXP Converter takes
/// 50,000 FE for a tenth, so that nothing is made by going round.
const FE: u32 = 40_000;
const PE: i32 = 1;
const TENTHS: u32 = 1;

/// Fills the item at `place` with up to `most` FE: what it took. With `keep` off nothing changes.
fn fill(host: &mut dyn ServerHost, place: &ItemPlace, most: u32, keep: bool) -> Option<u32> {
    let stack = place.stack(host).filter(|s| s.count() == 1)?;
    let mut put = None;
    let _ = host.transaction(|host, tx| {
        let scratch = host.scratch_stack(tx, stack.clone()).ok().flatten().ok_or(())?;
        let energy = scratch.capability(host, &mod_api::ITEM_ENERGY).ok_or(())?;
        let mut all = 0;
        // An item takes only so much at a time.
        while all < most {
            let took = energy.insert(host, tx, most - all);
            if took == 0 {
                break;
            }
            all += took;
        }
        drop(energy);
        put = Some(all);
        if !keep || all == 0 {
            return Err(());
        }
        let full = host.scratch_take(tx, &scratch).ok_or(())?;
        if place.extract(host, tx, &ItemResource::of(&stack), 1) != 1 || place.insert(host, tx, &ItemResource::of(&full), 1) != 1 {
            put = Some(0);
            return Err(());
        }
        Ok::<_, ()>(())
    });
    put
}

/// A second of it for her: why it stops, if it does.
fn second(host: &mut dyn ServerHost, p: &Caster) -> Result<(), &'static str> {
    let hands = [Hand::Main, Hand::Off].map(|hand| ItemPlace::PlayerHand { player: p.uuid, hand });
    let mut any = false;
    for place in &hands {
        match fill(host, place, FE, false) {
            None => {}
            Some(0) => any = true,
            Some(_) => {
                let free = p.free || p.game_mode == 1;
                if !free && crate::tome::pe_now(host, p.entity_id as u32) < PE {
                    return Err("Hand Charge stops: no PE left");
                }
                if !free && !crate::vexp::take_tenths(host, p.uuid, TENTHS) {
                    return Err("Hand Charge stops: it needs VEXP that isn't resting");
                }
                crate::orbs::pays_pe(host, p, PE);
                fill(host, place, FE, true);
                return Ok(());
            }
        }
    }
    Err(if any { "Hand Charge: full" } else { "Hold something that stores FE" })
}

static CLOCK: AtomicU32 = AtomicU32::new(0);

pub fn tick(host: &mut dyn ServerHost) {
    if CLOCK.fetch_add(1, Ordering::Relaxed) % 20 != 0 {
        return;
    }
    for p in &host.casters() {
        let me = p.entity_id as u32;
        if !crate::seiga::has_tag(host, me, TAG) {
            continue;
        }
        let end = if p.health <= 0.0 || p.game_mode == 3 { Err("") } else { second(host, p) };
        if let Err(why) = end {
            if let Some(e) = host.entity(me) {
                let _ = e.remove_tag(host, TAG);
            }
            if !why.is_empty() {
                host.action_bar(p.uuid, Text::literal(why));
                crate::items::sound(host, p, "minecraft:block.beacon.deactivate", 1.6);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nothing_is_made_by_going_round() {
        // Kappa Tech's converter: 500,000 FE a level.
        assert!(FE < 500_000 / 10 * TENTHS && PE > 0);
    }
}
