//! Chen, possessed (Lunatic tags her while she is): a click of her empty off hand is a shot, and
//! holding the use key goes on firing. The client asks, once the main hand had nothing to do with
//! the click; the server fires.

use std::collections::{HashMap, HashSet};
use std::sync::{LazyLock, Mutex};

use mod_api::{ClientHost, Hand, InteractionKey, InteractionKeyMappingTriggeredEvent, ItemPlace, ServerHost, Text};

use crate::items::{color, sound};
use crate::sdk::{Caster, SpellHost};
use crate::seiga::spell_boost;
use crate::shot::{form, shot_full};
use crate::vec::{V3, angle, v3};

const TAG: &str = "lunatic.chen_possession";
/// To the client: whether it may ask. To the server: a click.
pub const MAY: &str = "thkaguyamod_native:chen_may";
pub const CLICK: &str = "thkaguyamod_native:chen_click";
/// Ticks between shots: a held use key clicks every four.
const REST: u64 = 4;
const DAMAGE: f32 = 4.0;
/// What a shot costs in levels, as Reisen's gun.
const LEVELS: f32 = 0.02;

#[derive(Default)]
struct State {
    now: u64,
    asked: HashSet<u128>,
    ready: HashMap<u128, u64>,
    broke: HashMap<u128, u64>,
    may: HashSet<u128>,
    /// What the PE paid as each was possessed makes of her shots, until she is not.
    boost: HashMap<u128, f32>,
}

static STATE: LazyLock<Mutex<State>> = LazyLock::new(Default::default);
static CLIENT_MAY: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

pub fn receive(bytes: &[u8]) {
    CLIENT_MAY.store(bytes == [1], std::sync::atomic::Ordering::Relaxed);
}

pub fn client_clear() {
    CLIENT_MAY.store(false, std::sync::atomic::Ordering::Relaxed);
}

pub fn clicked(host: &mut dyn ClientHost, event: &InteractionKeyMappingTriggeredEvent) {
    if event.key == InteractionKey::Use && event.hand == Hand::Off && CLIENT_MAY.load(std::sync::atomic::Ordering::Relaxed) {
        let _ = host.send_payload_to_server(&mod_api::PayloadId(CLICK.into()), mod_api::PayloadBytes(Vec::new()));
    }
}

/// A client's click, from the network.
pub fn asked(player: u128) {
    if let Ok(mut s) = STATE.lock()
        && s.may.contains(&player)
    {
        s.asked.insert(player);
    }
}

fn empty(host: &mut dyn ServerHost, p: &Caster) -> bool {
    (ItemPlace::PlayerHand { player: p.uuid, hand: Hand::Off }).stack(host).is_none_or(|s| s.count() == 0)
}

fn fire(host: &mut dyn ServerHost, p: &Caster, now: u64) {
    if p.game_mode != 1 && !crate::gun::pay(host, p, LEVELS) {
        let tell = STATE.lock().is_ok_and(|mut s| s.broke.insert(p.uuid, now).is_none_or(|t| now >= t + 40));
        if tell {
            host.action_bar(p.uuid, Text::literal("Needs experience or VEXP"));
        }
        return;
    }
    // Saturation too, a little every other second of it.
    if p.game_mode != 1 && now % 40 < 4 {
        crate::seiga::hunger(host, p, 1);
    }
    let me = p.entity_id as u32;
    let boost = STATE.lock().ok().and_then(|s| s.boost.get(&p.uuid).copied()).unwrap_or(1.0);
    // From her left hand.
    let look = angle(p.yaw, p.pitch);
    let from = V3::from_array(p.position) + v3(0.0, f64::from(p.eye_height) - 0.2, 0.0) + angle(p.yaw - 90.0, 0.0) * 0.3 + look * 0.6;
    crate::fire_now(&p.dimension, me, |f| {
        let shot = shot_full(form::MEDIUM, color::RED, 0.35, DAMAGE * boost, 0, 50, 0);
        f.shot(from, look, 0.0, 1.5, 1.9, 0.04, V3::ZERO, shot);
    });
    sound(host, p, "minecraft:entity.snowball.throw", 1.5);
}

/// Each server tick.
pub fn tick(host: &mut dyn ServerHost) {
    let casters = host.casters();
    let Ok((now, asked, was)) = STATE.lock().map(|mut s| {
        s.now += 1;
        (s.now, std::mem::take(&mut s.asked), s.may.clone())
    }) else {
        return;
    };
    let may: HashSet<u128> = casters
        .iter()
        .filter(|p| p.health > 0.0 && p.game_mode != 3 && crate::seiga::has_tag(host, p.entity_id as u32, TAG))
        .map(|p| p.uuid)
        .collect();
    // Paid once, as the spell is cast; one who is only dead or away keeps what she paid for.
    let paid: HashSet<u128> = STATE.lock().map(|s| s.boost.keys().copied().collect()).unwrap_or_default();
    for p in casters.iter().filter(|p| p.health > 0.0 && (may.contains(&p.uuid) || paid.contains(&p.uuid))) {
        let on = crate::seiga::has_tag(host, p.entity_id as u32, TAG);
        if on && !paid.contains(&p.uuid) {
            let boost = spell_boost(host, p.entity_id as u32);
            STATE.lock().ok().map(|mut s| s.boost.insert(p.uuid, boost));
        } else if !on {
            STATE.lock().ok().map(|mut s| s.boost.remove(&p.uuid));
        }
    }
    if may != was {
        for p in host.players().server_players() {
            let on = may.contains(&p.uuid());
            if on != was.contains(&p.uuid()) {
                let _ = p.send_payload(host, &mod_api::PayloadId(MAY.into()), mod_api::PayloadBytes(vec![u8::from(on)]));
            }
        }
        if let Ok(mut s) = STATE.lock() {
            s.may = may.clone();
        }
    }
    for p in casters.iter().filter(|p| asked.contains(&p.uuid) && may.contains(&p.uuid)) {
        let rested = STATE.lock().is_ok_and(|mut s| {
            let ok = p.rested || s.ready.get(&p.uuid).is_none_or(|t| now >= *t);
            if ok {
                s.ready.insert(p.uuid, now + REST);
            }
            ok
        });
        if rested && empty(host, p) {
            fire(host, p, now);
        }
    }
}

pub fn forget() {
    if let Ok(mut s) = STATE.lock() {
        *s = State::default();
    }
    client_clear();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_who_is_possessed_may_ask() {
        asked(9);
        assert!(!STATE.lock().unwrap().asked.contains(&9));
        STATE.lock().unwrap().may.insert(8);
        asked(8);
        assert!(STATE.lock().unwrap().asked.contains(&8));
        receive(&[1]);
        assert!(CLIENT_MAY.load(std::sync::atomic::Ordering::Relaxed));
        receive(&[0]);
        assert!(!CLIENT_MAY.load(std::sync::atomic::Ordering::Relaxed));
    }
}
