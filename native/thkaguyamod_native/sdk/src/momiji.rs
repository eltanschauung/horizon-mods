//! Momiji's Scimitar: used, it sends a tall, thin slice of wind straight ahead. With a shield in her
//! other hand (her Wolf Shield is one) the click is the shield's.

use std::time::Duration;

use mod_api::{Hand, ItemPlace, ServerHost, Text};

use crate::items::{color, cooled, sound};
use crate::sdk::{Caster, SpellHost};
use crate::shot::{form, shot_full};
use crate::vec::{V3, angle, v3};

pub const SCIMITAR: &str = "lunatic:momiji_scimitar";
const DAMAGE: f32 = 5.0;
const LEVELS: f32 = 0.05;
const WAIT: Duration = Duration::from_millis(900);
const SPEED: f64 = 1.4;
const LIFE: i32 = 20;
/// Gusts above and below the middle one, how far apart, and how far the ends trail behind.
const HALF: i32 = 4;
const APART: f64 = 0.32;
const TRAILS: f64 = 0.7;

/// Where gust `i` of the slice is, up the blade and back from its edge.
fn place(i: i32) -> (f64, f64) {
    let far = f64::from(i) / f64::from(HALF);
    (f64::from(i) * APART, far * far * TRAILS)
}

fn shielded(host: &mut dyn ServerHost, p: &Caster) -> bool {
    (ItemPlace::PlayerHand { player: p.uuid, hand: Hand::Off }).stack(host).is_some_and(|s| s.item().id(host) == "minecraft:shield")
}

/// Whether the click was hers.
pub fn slice(host: &mut dyn ServerHost, p: &Caster) -> bool {
    if shielded(host, p) {
        return false;
    }
    if !cooled(p.uuid, "momiji_slice", WAIT) {
        return true;
    }
    if p.game_mode != 1 {
        if !crate::gun::pay(host, p, LEVELS) {
            if cooled(p.uuid, "momiji_xp", Duration::from_secs(2)) {
                host.action_bar(p.uuid, Text::literal("Needs experience or VEXP"));
            }
            return true;
        }
        crate::seiga::hunger(host, p, 1);
    }
    let look = angle(p.yaw, p.pitch);
    let up = angle(p.yaw, p.pitch - 90.0);
    let from = V3::from_array(p.position) + v3(0.0, f64::from(p.eye_height) - 0.2, 0.0) + look * 1.2;
    crate::fire_now(&p.dimension, p.entity_id as u32, |f| {
        for i in -HALF..=HALF {
            let (high, back) = place(i);
            let d = shot_full(form::WIND, color::WHITE, 0.4, DAMAGE, 0, LIFE, 0);
            f.shot(from + up * high - look * back, look, 0.0, SPEED, SPEED, 0.0, V3::ZERO, d);
        }
    });
    sound(host, p, "minecraft:entity.player.attack.sweep", 0.8);
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_slice_is_tall_and_its_middle_leads() {
        let (top, back) = place(HALF);
        let (bottom, _) = place(-HALF);
        assert!(top - bottom > 2.0 && back > place(1).1 && place(0) == (0.0, 0.0));
        let up = angle(30.0, -90.0);
        assert!(up.y > 0.99, "level, the blade stands upright");
        assert!(crate::sdk::ITEMS.contains(&"thkaguyamod:momiji_scimitar") && crate::moved::name(SCIMITAR).is_some());
    }
}
