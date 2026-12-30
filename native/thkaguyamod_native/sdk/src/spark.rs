//! Marisa's bombs and her Comet Spark. In her hands a bomb does not only wipe out danmaku: rings of
//! her stars burst out of it, for next to nothing. With her heart awake it fires the Comet Spark too,
//! a beam that goes where she looks for as long as it lasts, throwing stars off itself; her spell
//! (Lunatic asks with [`FIRE_TAG`]) fires a longer one. The bombs that drop are Arcadian Dream's: it
//! wipes out its own danmaku and takes the bomb itself, but only when there was some.

use std::collections::HashMap;
use std::sync::{LazyLock, Mutex};
use std::time::Duration;

use mod_api::{HostTransaction, ItemPlace, ItemResource, ItemStack, ServerHost, Text};

use crate::items::{color, cooled, sound};
use crate::orbs::pays_pe;
use crate::pattern::Fire;
use crate::sdk::{Caster, SpellHost};
use crate::seiga::{has_tag, hunger, pay_levels, pe_boost};
use crate::shot::{RAINBOW, Shot, form, laser, shot_full};
use crate::vec::{V3, angle, v3};

pub const FIRE_TAG: &str = "thkaguyamod.marisa_spark";
/// On her for a moment: Touhou Mobs wipes out its danmaku about her.
const BOMBED_TAG: &str = "thkaguyamod.bombed";
const HER_TAGS: [&str; 3] = ["lunatic.character.Kirisame_Marisa", "lunatic.all_characters", "lunatic.passive.kirisame_marisa"];
const OFF_TAG: &str = "lunatic.passive_off.kirisame_marisa";
const AWAKE_TAG: &str = "gensokyo_flight.heart_awake";

const DROPPED: &str = "arcadiandream:bomb_item";
const BOMBS: [&str; 2] = [DROPPED, "thkaguyamod:bomb_item"];
const BOMB_LEVELS: f32 = 0.03;
const WIPES: f64 = 16.0;
const STAR_DAMAGE: f32 = 5.0;
/// The wait Arcadian Dream puts on its bomb.
const BOMB_REST: i32 = 100;

/// The bomb's beam and the spell's: how long each lasts, what a hit does, and the PE it takes.
const BOMB_BEAM: (u64, f32, i32) = (40, 8.0, 5);
const SPELL_BEAM: (u64, f32, i32) = (70, 11.0, 10);
const TENTHS: u32 = 8;
const LEVELS: f32 = 0.4;
const HUNGER: i32 = 8;
const REST: u64 = 30 * 20;
const LONG: f64 = 40.0;
const WIDE: f32 = 0.8;
const TRAIL_DAMAGE: f32 = 3.0;

struct Beam {
    shot: u32,
    until: u64,
    boost: f32,
}

/// A bomb used, and how many she had: it is taken if Arcadian Dream did not.
struct Used {
    player: u128,
    had: u32,
}

#[derive(Default)]
struct State {
    now: u64,
    beams: HashMap<u32, Beam>,
    ready: HashMap<u128, u64>,
    used: Vec<Used>,
    bombed: Vec<(u32, u64)>,
}

static STATE: LazyLock<Mutex<State>> = LazyLock::new(Default::default);

fn slots(player: u128) -> impl Iterator<Item = ItemPlace> {
    (0..36).chain([-106]).map(move |slot| ItemPlace::PlayerSlot { player, slot })
}

fn bombs(host: &mut dyn ServerHost, player: u128) -> u32 {
    let stacks: Vec<ItemStack> = slots(player).filter_map(|s| s.stack(host)).collect();
    stacks.iter().filter(|s| s.item().id(host) == DROPPED).map(|s| s.count()).sum()
}

fn say(host: &mut dyn ServerHost, p: &Caster, text: impl Into<String>) {
    host.action_bar(p.uuid, Text::literal(text.into()));
}

/// `stack` used: her own danmaku goes out with it.
pub fn used(host: &mut dyn ServerHost, stack: &ItemStack) {
    let item = stack.item().id(host);
    if !BOMBS.contains(&item.as_str()) {
        return;
    }
    let Some(p) = host.acting_caster() else { return };
    let me = p.entity_id as u32;
    let tags = host.entity(me).and_then(|e| e.tags(host)).unwrap_or_default();
    let on = |tag: &str| tags.iter().any(|t| t == tag);
    if p.game_mode == 3 || on(OFF_TAG) || !HER_TAGS.iter().any(|t| on(t)) {
        return;
    }
    let Some(player) = host.player(p.uuid) else { return };
    if player.has_item_cooldown(host, &item) == Some(true) || !cooled(p.uuid, "marisa_bomb", Duration::from_secs(2)) {
        return;
    }
    if p.game_mode != 1 && !crate::gun::pay(host, &p, BOMB_LEVELS) {
        say(host, &p, "Needs experience or VEXP");
        return;
    }
    if p.game_mode != 1 {
        hunger(host, &p, 1);
    }
    let at = V3::from_array(p.position) + v3(0.0, f64::from(p.eye_height) * 0.7, 0.0);
    crate::wipe(&p.dimension, at, WIPES, me);
    for b in crate::foreign::near(host, &p.dimension, at, WIPES, me) {
        // Arcadian Dream counts its own, for the stars it gives.
        if !(b.arcadian && item == DROPPED) {
            let _ = b.entity.remove(host, mod_api::RemovalReason::Discarded);
        }
    }
    if let Some(e) = host.entity(me) {
        let _ = e.add_tag(host, BOMBED_TAG);
    }
    let had = bombs(host, p.uuid);
    if let Ok(mut s) = STATE.lock() {
        let now = s.now;
        s.bombed.push((me, now + 2));
        if item == DROPPED && p.game_mode != 1 && !p.free {
            s.used.push(Used { player: p.uuid, had });
        }
    }
    let boost = pe_boost(host, me);
    crate::fire_now(&p.dimension, me, |f| stars(f, at, p.yaw, boost));
    sound(host, &p, "minecraft:entity.firework_rocket.large_blast", 1.2);
    let (ticks, damage, pe) = BOMB_BEAM;
    if on(AWAKE_TAG) && pays_pe(host, &p, pe) {
        beam(host, &p, ticks, damage);
    }
}

/// Three rings of stars, one above another.
fn stars(f: &mut Fire<'_>, at: V3, yaw: f32, boost: f32) {
    for ring in 0..3 {
        for i in 0..14 {
            let way = angle(yaw + 360.0 / 14.0 * (i as f32 + 0.5 * (ring % 2) as f32), -14.0 + 14.0 * ring as f32);
            let d = shot_full(form::STAR, RAINBOW, 0.4, STAR_DAMAGE * boost, 3 * ring, 3 * ring + 35, 0);
            f.shot(at + way * 0.8, way, 0.0, 0.6, 1.2, 0.04, V3::ZERO, d);
        }
    }
}

fn eye(p: &Caster) -> V3 {
    V3::from_array(p.position) + v3(0.0, f64::from(p.eye_height), 0.0)
}

fn beam(host: &mut dyn ServerHost, p: &Caster, ticks: u64, damage: f32) {
    let me = p.entity_id as u32;
    let look = angle(p.yaw, p.pitch);
    let up = f64::from(p.eye_height) - 0.4;
    let ids = crate::fire_now(&p.dimension, me, |f| {
        let d = shot_full(form::SMALL, color::RED, WIDE, damage, 0, ticks as i32, 0);
        f.shot(eye(p) + look, look, 0.0, 0.0, 0.0, 0.0, V3::ZERO, d);
        if let Some(s) = f.out.last_mut() {
            s.laser = laser::SET;
            s.anchor = crate::shot::Anchor::Entity(me);
            (s.set_length, s.y_offset, s.max_length) = (1.2, up, LONG);
        }
    });
    let Some(shot) = ids.first().copied() else { return };
    if let Ok(mut s) = STATE.lock() {
        let until = s.now + ticks;
        s.beams.insert(me, Beam { shot, until, boost: damage / BOMB_BEAM.1 });
    }
    sound(host, p, "minecraft:entity.warden.sonic_boom", 1.3);
}

/// Before the shots of a level move: her beam goes where she looks, no further than the wall there.
pub fn guide(host: &dyn ServerHost, dimension: &str, shots: &mut [Shot]) {
    let Ok(s) = STATE.lock() else { return };
    if s.beams.is_empty() {
        return;
    }
    for shot in shots.iter_mut().filter(|s| s.laser == laser::SET) {
        let Some(b) = s.beams.get(&shot.owner).filter(|b| b.shot == shot.id) else { continue };
        let Some(e) = host.entity(shot.owner) else { continue };
        let (Some([yaw, pitch]), Some(at)) = (e.rotation(host), e.position(host)) else { continue };
        let up = shot.y_offset;
        aim(shot, angle(yaw, pitch), b.until.saturating_sub(s.now), |to| {
            let from = V3::from_array(at) + v3(0.0, up, 0.0);
            crate::suwako::stopped(host, dimension, from, from + to).map(|w| (w - from).length())
        });
    }
}


fn aim(s: &mut Shot, look: V3, left: u64, wall: impl FnOnce(V3) -> Option<f64>) {
    s.angle = look;
    s.color = (left / 4 % 7) as u8;
    s.max_length = wall(look * LONG).map_or(LONG, |far| (far - s.set_length).max(0.1));
    s.length = s.length.min(s.max_length);
    s.dirty = true;
}

/// Each server tick.
pub fn tick(host: &mut dyn ServerHost) {
    let casters = host.casters();
    let (now, used, trails) = {
        let Ok(mut s) = STATE.lock() else { return };
        s.now += 1;
        let now = s.now;
        s.beams.retain(|id, b| now < b.until && casters.iter().any(|p| p.entity_id as u32 == *id && p.health > 0.0));
        let trails: Vec<(u32, f32)> = s.beams.iter().map(|(id, b)| (*id, b.boost)).collect();
        (now, std::mem::take(&mut s.used), trails)
    };
    let over: Vec<u32> = STATE.lock().map(|mut s| s.bombed.extract_if(.., |b| now >= b.1).map(|b| b.0).collect()).unwrap_or_default();
    for id in over {
        if let Some(e) = host.entity(id) {
            let _ = e.remove_tag(host, BOMBED_TAG);
        }
    }
    for u in used {
        take(host, &u);
    }
    if now % 3 == 0 {
        for (me, boost) in trails {
            let Some(p) = casters.iter().find(|p| p.entity_id as u32 == me) else { continue };
            crate::fire_now(&p.dimension, me, |f| trail(f, eye(p) - v3(0.0, 0.4, 0.0), p.yaw, p.pitch, now, boost));
        }
    }
    for p in &casters {
        let me = p.entity_id as u32;
        if has_tag(host, me, FIRE_TAG) {
            if let Some(e) = host.entity(me) {
                let _ = e.remove_tag(host, FIRE_TAG);
            }
            cast(host, p, now);
        }
    }
}

/// Two stars that wind about the beam as they leave it.
fn trail(f: &mut Fire<'_>, at: V3, yaw: f32, pitch: f32, now: u64, boost: f32) {
    let a = now as f32 * 0.45;
    for turn in [0.0, std::f32::consts::PI] {
        let (s, c) = (a + turn).sin_cos();
        let way = angle(yaw + 11.0 * c, (pitch + 11.0 * s).clamp(-90.0, 90.0));
        f.shot(at + way * 1.4, way, 0.0, 1.0, 1.6, 0.05, V3::ZERO, shot_full(form::SMALL_STAR, RAINBOW, 0.35, TRAIL_DAMAGE * boost, 0, 30, 0));
    }
}

/// One of her bombs, if she still has as many as before she used it.
fn take(host: &mut dyn ServerHost, u: &Used) {
    if u.had == 0 || bombs(host, u.player) < u.had {
        return;
    }
    let Some(place) = slots(u.player).find(|s| s.stack(host).is_some_and(|s| s.item().id(host) == DROPPED)) else { return };
    let Some(stack) = place.stack(host) else { return };
    let taken = host.transaction(|host, tx| (place.extract(host, tx, &ItemResource::of(&stack), 1) == 1).then_some(()).ok_or(()));
    if taken.is_ok()
        && let Some(player) = host.player(u.player)
    {
        let _ = player.set_item_cooldown(host, DROPPED, BOMB_REST);
    }
}

fn cast(host: &mut dyn ServerHost, p: &Caster, now: u64) {
    let me = p.entity_id as u32;
    let (ticks, damage, pe) = SPELL_BEAM;
    if !has_tag(host, me, AWAKE_TAG) {
        say(host, p, "Needs an awake heart");
        return;
    }
    let wait = STATE.lock().ok().and_then(|s| s.ready.get(&p.uuid).copied()).unwrap_or(0);
    if now < wait && !p.rested {
        say(host, p, format!("Comet Spark recharging: {}s", (wait - now).div_ceil(20)));
        return;
    }
    if !p.free && p.game_mode != 1 && crate::tome::pe_now(host, me) < pe {
        say(host, p, format!("Needs {pe} PE"));
        return;
    }
    if !pay_levels(host, p, TENTHS, LEVELS) {
        say(host, p, "Needs experience or VEXP");
        return;
    }
    pays_pe(host, p, pe);
    if p.game_mode != 1 {
        hunger(host, p, HUNGER);
    }
    if let Ok(mut s) = STATE.lock() {
        s.ready.retain(|_, t| now < *t);
        s.ready.insert(p.uuid, now + REST);
    }
    beam(host, p, ticks, damage);
}

pub fn forget() {
    if let Ok(mut s) = STATE.lock() {
        *s = State { now: s.now, ..Default::default() };
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::vec::Rng;

    fn shots(f: impl FnOnce(&mut Fire<'_>)) -> Vec<Shot> {
        let (mut out, mut rng) = (Vec::new(), Rng::new(7));
        f(&mut Fire { out: &mut out, rng: &mut rng });
        out
    }

    #[test]
    fn stars_burst_all_around() {
        let all = shots(|f| stars(f, V3::ZERO, 20.0, 1.0));
        assert_eq!(all.len(), 42);
        for (x, z) in [(1.0, 0.0), (-1.0, 0.0), (0.0, 1.0), (0.0, -1.0)] {
            assert!(all.iter().any(|s| s.angle.x * x + s.angle.z * z > 0.9));
        }
        assert!(all.iter().all(|s| s.color < 8));
    }

    #[test]
    fn the_trail_goes_the_beams_way() {
        for now in 0..30 {
            let all = shots(|f| trail(f, V3::ZERO, 0.0, 0.0, now, 1.0));
            assert!(all.len() == 2 && all.iter().all(|s| s.angle.z > 0.95));
        }
    }

    #[test]
    fn the_beam_stops_at_a_wall() {
        let mut s = shots(|f| f.shot(V3::ZERO, v3(0.0, 0.0, 1.0), 0.0, 0.0, 0.0, 0.0, V3::ZERO, shot_full(form::SMALL, 0, WIDE, 1.0, 0, 40, 0))).remove(0);
        (s.laser, s.set_length, s.length) = (laser::SET, 1.2, 30.0);
        aim(&mut s, v3(1.0, 0.0, 0.0), 40, |_| Some(9.2));
        assert!((s.length - 8.0).abs() < 1e-9 && s.angle.x == 1.0 && s.dirty);
        aim(&mut s, v3(1.0, 0.0, 0.0), 3, |_| None);
        assert_eq!(s.max_length, LONG);
    }
}
