//! Cirno's Freezing Danmaku (Lunatic's Magic page asks with [`FIRE_TAG`]): icicles, each with a 1 in
//! 4 chance to freeze what it hits: Slowness X for three seconds and powder snow's frostbite.

use std::collections::HashSet;
use std::sync::{LazyLock, Mutex};

use mod_api::{ServerHost, Text};

use crate::items::{color, sound};
use crate::sdk::{Caster, SpellHost};
use crate::seiga::{has_tag, hunger, pay_levels, spell_boost};
use crate::shot::{form, shot_full};
use crate::vec::{V3, angle, v3};

pub const FIRE_TAG: &str = "thkaguyamod.cirno_fire";
const SHOTS: i32 = 3;
const SPREAD: f32 = 6.0;
const DAMAGE: f32 = 2.4;
const TENTHS: u32 = 8;
const LEVELS: f32 = 0.4;
const FREEZE_CHANCE: f32 = 0.25;
pub const FREEZE_TICKS: i32 = 60;
/// Frozen ticks given: past the 140 that freeze, and melting two a tick out of snow.
pub const FROZEN: i32 = 140 + FREEZE_TICKS * 2;

static OURS: LazyLock<Mutex<HashSet<u32>>> = LazyLock::new(Default::default);
static ROLL: Mutex<u32> = Mutex::new(0x2545_f491);

/// Whether shot `id` freezes what it hit.
pub fn freezes(id: u32) -> bool {
    if !OURS.lock().is_ok_and(|o| o.contains(&id)) {
        return false;
    }
    let Ok(mut r) = ROLL.lock() else { return false };
    *r ^= *r << 13;
    *r ^= *r >> 17;
    *r ^= *r << 5;
    (*r as f32 / u32::MAX as f32) < FREEZE_CHANCE
}

/// Shots that freeze as hers do.
pub fn chill(ids: impl IntoIterator<Item = u32>) {
    if let Ok(mut o) = OURS.lock() {
        if o.len() > 4096 {
            o.clear();
        }
        o.extend(ids);
    }
}

fn fire(host: &mut dyn ServerHost, p: &Caster) {
    let me = p.entity_id as u32;
    if !pay_levels(host, p, TENTHS, LEVELS) {
        host.action_bar(p.uuid, Text::literal("Needs experience or VEXP"));
        return;
    }
    if p.game_mode != 1 {
        hunger(host, p, 8);
    }
    let damage = DAMAGE * spell_boost(host, me);
    let from = V3::from_array(p.position) + v3(0.0, f64::from(p.eye_height), 0.0) + angle(p.yaw, p.pitch) * 0.8;
    let ids = crate::fire_now(&p.dimension, me, |f| {
        for i in 0..SHOTS {
            let yaw = p.yaw + (i - SHOTS / 2) as f32 * SPREAD;
            f.shot(from, angle(yaw, p.pitch), 0.0, 1.6, 2.0, 0.0, V3::ZERO, shot_full(form::CRYSTAL, color::AQUA, 0.3, damage, 0, 60, 0));
        }
    });
    chill(ids);
    sound(host, p, "minecraft:block.glass.break", 1.6);
}

pub fn tick(host: &mut dyn ServerHost) {
    for p in host.casters() {
        let me = p.entity_id as u32;
        if has_tag(host, me, FIRE_TAG) {
            if let Some(e) = host.entity(me) {
                let _ = e.remove_tag(host, FIRE_TAG);
            }
            fire(host, &p);
        }
    }
}
