//! Reimu's yin-yang orbs: while her heart is awake four of them circle her, and
//! every blow that lands on her makes them stronger, as do power items ([`POWER_TAG`], from
//! Lunatic, for Arcadian Dream's). The Purification Rod sends them out at whatever
//! is before her, hard and dear (Lunatic asks with [`ROD_TAG`], and may while [`READY_TAG`] is on
//! her); her spell sends them out with its danmaku, weaker ([`FIRE_TAG`]). They come back after a
//! while with what they had gathered spent.

use std::collections::HashMap;
use std::sync::{LazyLock, Mutex};

use mod_api::{ClientHost, PipelineQuad, ServerHost, Text};

use crate::bugs::{Batch, shade};
use crate::items::{color, sound};
use crate::props::{Drawn, Thing};
use crate::sdk::{Caster, SpellHost};
use crate::seiga::{hunger, pay_levels, spell_boost};
use crate::shot::{form, shot_full};
use crate::vec::{V3, angle, v3};

pub const FIRE_TAG: &str = "thkaguyamod.reimu_fire";
pub const ROD_TAG: &str = "thkaguyamod.reimu_rod";
/// With how much after it.
const POWER_TAG: &str = "thkaguyamod.orb_power.";
pub const READY_TAG: &str = "thkaguyamod.orbs_ready";
/// Hers by being her, by having everyone's passives, or lent.
const HER_TAGS: [&str; 3] = ["lunatic.character.Hakurei_Reimu", "lunatic.all_characters", "lunatic.passive.hakurei_reimu"];
const OFF_TAG: &str = "lunatic.passive_off.hakurei_reimu";
const AWAKE_TAG: &str = "gensokyo_flight.heart_awake";

const ORBS: usize = 4;
/// Blows they can gather.
const MOST: u8 = 10;
/// Blows closer together than this count as one, as they do for her health.
const APART: u64 = 10;
const AWAY: u64 = 6 * 20;

/// By the rod: what one does with nothing gathered, more for each blow, and what sending them costs.
const ROD_DAMAGE: f32 = 8.0;
const ROD_EACH: f32 = 1.2;
const ROD_PE: i32 = 8;
const ROD_HUNGER: i32 = 16;
const ROD_TENTHS: u32 = 5;
const ROD_LEVELS: f32 = 0.25;
/// By the spell.
const SPELL_DAMAGE: f32 = 5.0;
const SPELL_EACH: f32 = 0.5;
const SPELL_TENTHS: u32 = 8;
const SPELL_LEVELS: f32 = 0.4;
const SPELL_HUNGER: i32 = 8;
const SPELL_REST: u64 = 15 * 20;
const AMULET_DAMAGE: f32 = 4.0;

#[derive(Default)]
struct Her {
    me: u32,
    circling: bool,
    power: u8,
    told: u8,
    struck: u64,
    back: u64,
    ready: u64,
}

#[derive(Default)]
struct State {
    now: u64,
    by: HashMap<u128, Her>,
}

static STATE: LazyLock<Mutex<State>> = LazyLock::new(Default::default);

/// What one orb does with `power` gathered.
fn harm(rod: bool, power: u8) -> f32 {
    let (base, each) = if rod { (ROD_DAMAGE, ROD_EACH) } else { (SPELL_DAMAGE, SPELL_EACH) };
    base + each * f32::from(power.min(MOST))
}

/// From the damage hook: a blow landed on `victim`.
pub fn struck(victim: u32) {
    let Ok(mut s) = STATE.lock() else { return };
    let now = s.now;
    if let Some(h) = s.by.values_mut().find(|h| h.me == victim && h.circling)
        && (h.struck == 0 || now >= h.struck + APART)
    {
        h.struck = now.max(1);
        h.power = (h.power + 1).min(MOST);
    }
}

/// A power item used: `more` gathered at once, as that many blows would.
pub fn empower(player: u128, more: u8) {
    if let Ok(mut s) = STATE.lock()
        && let Some(h) = s.by.get_mut(&player)
    {
        h.power = h.power.saturating_add(more).min(MOST);
    }
}

/// Takes `pe` from her heart: false without that much.
pub(crate) fn pays_pe(host: &mut dyn ServerHost, p: &Caster, pe: i32) -> bool {
    if p.free || p.game_mode == 1 {
        return true;
    }
    let me = p.entity_id as u32;
    if crate::tome::pe_now(host, me) < pe {
        return false;
    }
    host.entity(me).is_some_and(|e| e.add_tag(host, &format!("gensokyo_flight.pe_cost.{}", pe * 10)))
}

/// Where orb `i` is about her feet at `time`, in ticks.
fn place(i: usize, time: f64) -> V3 {
    let a = time * 0.09 + std::f64::consts::TAU * i as f64 / ORBS as f64;
    v3(a.cos() * 1.5, 0.75 + 0.12 * (time * 0.07 + i as f64 * 1.6).sin(), a.sin() * 1.5)
}

/// Sends out those that circle her.
fn send(host: &mut dyn ServerHost, p: &Caster, damage: f32) {
    let feet = V3::from_array(p.position);
    let from = feet + v3(0.0, f64::from(p.eye_height) * 0.7, 0.0);
    let ids = crate::fire_now(&p.dimension, p.entity_id as u32, |f| {
        for i in 0..ORBS {
            let aside = (i as f32 - (ORBS - 1) as f32 / 2.0) * 24.0;
            let way = angle(p.yaw + aside, (p.pitch - 8.0).max(-89.0));
            f.shot(from + way * 1.2, way, 0.0, 0.7, 1.4, 0.06, V3::ZERO, shot_full(form::ORB, color::RED, 0.6, damage, 0, 80, 0));
        }
    });
    crate::ran::seek(host, p, &ids);
    if let Ok(mut s) = STATE.lock() {
        let now = s.now;
        if let Some(h) = s.by.get_mut(&p.uuid) {
            (h.power, h.told, h.circling) = (0, 0, false);
            h.back = if p.rested { now + 20 } else { now + AWAY };
        }
    }
}

/// Lunatic took the use of her rod for them.
fn by_rod(host: &mut dyn ServerHost, p: &Caster, power: u8) {
    if crate::tome::pe_now(host, p.entity_id as u32) < ROD_PE && !p.free && p.game_mode != 1 {
        host.action_bar(p.uuid, Text::literal("Not enough PE to send out the orbs"));
        return;
    }
    if !pay_levels(host, p, ROD_TENTHS, ROD_LEVELS) {
        host.action_bar(p.uuid, Text::literal("Needs experience or VEXP"));
        return;
    }
    pays_pe(host, p, ROD_PE);
    if p.game_mode != 1 {
        hunger(host, p, ROD_HUNGER);
    }
    send(host, p, harm(true, power));
    sound(host, p, "minecraft:entity.evoker.cast_spell", 1.3);
}

/// A ring of amulets about her and a fan at what she looks at, her orbs with them.
fn barrage(host: &mut dyn ServerHost, p: &Caster, circling: bool, power: u8, awake: bool) {
    if !awake {
        host.action_bar(p.uuid, Text::literal("Needs an awake heart"));
        return;
    }
    let wait = STATE.lock().ok().and_then(|s| Some(s.by.get(&p.uuid)?.ready.saturating_sub(s.now))).unwrap_or(0);
    if wait > 0 && !p.rested {
        host.action_bar(p.uuid, Text::literal(format!("Recharging: {}s", wait.div_ceil(20))));
        return;
    }
    if !pay_levels(host, p, SPELL_TENTHS, SPELL_LEVELS) {
        host.action_bar(p.uuid, Text::literal("Needs experience or VEXP"));
        return;
    }
    if p.game_mode != 1 {
        hunger(host, p, SPELL_HUNGER);
    }
    let me = p.entity_id as u32;
    let boost = spell_boost(host, me);
    let from = V3::from_array(p.position) + v3(0.0, f64::from(p.eye_height) * 0.8, 0.0);
    crate::fire_now(&p.dimension, me, |f| {
        for ring in 0..2 {
            for i in 0..16 {
                let way = angle(p.yaw + 22.5 * (i as f32 + 0.5 * ring as f32), 0.0);
                let tint = if ring == 0 { color::RED } else { color::WHITE };
                let d = shot_full(form::TALISMAN, tint, 0.35, AMULET_DAMAGE * boost, 5 * ring, 5 * ring + 40, 0);
                f.shot(from + way * 0.8, way, 0.0, 0.6, 1.0, 0.03, V3::ZERO, d);
            }
        }
        for i in -3..=3 {
            let way = angle(p.yaw + 7.0 * i as f32, p.pitch);
            f.shot(from + way * 0.8, way, 0.0, 1.0, 1.6, 0.04, V3::ZERO, shot_full(form::AMULET, color::RED, 0.35, AMULET_DAMAGE * boost, 0, 45, 0));
        }
    });
    if circling {
        send(host, p, harm(false, power) * boost);
    }
    if let Ok(mut s) = STATE.lock() {
        let now = s.now;
        s.by.entry(p.uuid).or_default().ready = now + SPELL_REST;
    }
    sound(host, p, "minecraft:entity.evoker.cast_spell", 1.1);
}

/// Each server tick.
pub fn tick(host: &mut dyn ServerHost, drawn: &mut Vec<(String, Drawn)>) {
    let casters = host.casters();
    {
        let Ok(mut s) = STATE.lock() else { return };
        s.now += 1;
        s.by.retain(|id, _| casters.iter().any(|p| p.uuid == *id));
    }
    for p in &casters {
        let me = p.entity_id as u32;
        let Some(e) = host.entity(me) else { continue };
        let tags = e.tags(host).unwrap_or_default();
        let on = |tag: &str| tags.iter().any(|t| t == tag);
        for t in tags.iter() {
            if let Some(more) = t.strip_prefix(POWER_TAG) {
                let _ = e.remove_tag(host, t);
                empower(p.uuid, more.parse().unwrap_or(0));
            }
        }
        let awake = on(AWAKE_TAG);
        let has = awake && !on(OFF_TAG) && HER_TAGS.iter().any(|t| on(t)) && p.health > 0.0 && p.game_mode != 3;
        let (circling, power, news) = {
            let Ok(mut s) = STATE.lock() else { return };
            let now = s.now;
            if !has && !s.by.contains_key(&p.uuid) {
                (false, 0, false)
            } else {
                let h = s.by.entry(p.uuid).or_default();
                h.me = me;
                h.circling = has && now >= h.back;
                if !has {
                    h.power = 0;
                }
                let news = h.power > h.told;
                h.told = h.power;
                (h.circling, h.power, news)
            }
        };
        if news {
            host.action_bar(p.uuid, Text::literal(format!("Yin-Yang Orbs: {power}/{MOST}")));
        }
        if circling {
            drawn.push((p.dimension.clone(), Drawn::Thing { what: Thing::Orbs, owner: me, at: V3::ZERO, way: v3(f64::from(power), 0.0, 0.0) }));
        }
        if circling != on(READY_TAG) {
            let _ = if circling { e.add_tag(host, READY_TAG) } else { e.remove_tag(host, READY_TAG) };
        }
        if on(ROD_TAG) {
            let _ = e.remove_tag(host, ROD_TAG);
            if circling {
                by_rod(host, p, power);
            }
        }
        if on(FIRE_TAG) {
            let _ = e.remove_tag(host, FIRE_TAG);
            barrage(host, p, circling && !on(ROD_TAG), power, awake);
        }
    }
}

/// How strong `player`'s are now, for her spell screen; nothing for who has none.
pub fn about(player: u128) -> String {
    let Ok(s) = STATE.lock() else { return String::new() };
    let Some(h) = s.by.get(&player) else { return String::new() };
    if !h.circling {
        return "Orbs: none with you now".to_owned();
    }
    let p = h.power;
    format!("{ORBS} orbs, level {p} of {MOST}\nEach does {:.1} damage sent by the rod, {:.1} by the spell", harm(true, p), harm(false, p))
}

pub fn forget() {
    if let Ok(mut s) = STATE.lock() {
        s.by.clear();
    }
    client_clear();
}

// ---- On the client ----

pub const SPRITE: &str = "thkaguyamod:entity/orb/yin_yang_ball";
/// Faces from its top to its bottom, and round it.
const DOWN: usize = 8;
const ROUND: usize = 16;

/// Each orb's owner, and where they were a tick ago and are.
#[derive(Default)]
struct Eyes {
    time: u64,
    seen: Vec<(u32, u8, V3, V3)>,
}

static EYES: LazyLock<Mutex<Eyes>> = LazyLock::new(Default::default);

pub fn client_clear() {
    if let Ok(mut e) = EYES.lock() {
        e.seen.clear();
    }
}

pub fn client_tick(host: &dyn ClientHost) {
    let Ok(mut e) = EYES.lock() else { return };
    e.time += 1;
    let old = std::mem::take(&mut e.seen);
    for (owner, power) in crate::props::orbs() {
        let Some(at) = host.entity(owner).and_then(|o| o.position(host)).map(V3::from_array) else { continue };
        let was = old.iter().find(|o| o.0 == owner).map_or(at, |o| o.3);
        e.seen.push((owner, power, if (was - at).length() < 8.0 { was } else { at }, at));
    }
}

pub fn any() -> bool {
    EYES.lock().is_ok_and(|e| !e.seen.is_empty())
}

/// `p` turned about x, then y, then z.
fn turned([x, y, z]: [f64; 3], p: V3) -> V3 {
    let (s, c) = x.sin_cos();
    let p = v3(p.x, p.y * c - p.z * s, p.y * s + p.z * c);
    let (s, c) = y.sin_cos();
    let p = v3(p.x * c + p.z * s, p.y, p.z * c - p.x * s);
    let (s, c) = z.sin_cos();
    v3(p.x * c - p.y * s, p.x * s + p.y * c, p.z)
}

/// A ball of radius 1: each face's corners from its middle, and where they are on its picture, which
/// is Touhou Mobs' orb as it looks from outside, laid out once round and top to bottom. (Its own 51
/// crossed bars smear: they lie in one another, and the game draws them in no order.)
static BALL: LazyLock<Vec<([V3; 4], [[f32; 2]; 4])>> = LazyLock::new(|| {
    use std::f64::consts::{PI, TAU};
    let corner = |down: usize, step: usize| {
        let (v, u) = (down as f64 / DOWN as f64, step as f64 / ROUND as f64);
        let ((s, c), (z, x)) = ((PI * v).sin_cos(), (TAU * u).sin_cos());
        (v3(x * s, c, z * s), [u as f32, v as f32])
    };
    let mut faces = Vec::with_capacity(DOWN * ROUND);
    for down in 0..DOWN {
        for step in 0..ROUND {
            let c = [corner(down, step + 1), corner(down + 1, step + 1), corner(down + 1, step), corner(down, step)];
            faces.push((c.map(|c| c.0), c.map(|c| c.1)));
        }
    }
    faces
});

/// One orb `wide` across at `at`, rolled round by `spin`.
pub fn one(out: &mut Batch, at: V3, spin: f64, wide: f64, shade: f32) {
    let l = (shade.clamp(0.0, 1.0) * 255.0) as u32;
    let argb = 0xFF00_0000 | l << 16 | l << 8 | l;
    // All of it turns as one.
    let [x, y, z] = [v3(1.0, 0.0, 0.0), v3(0.0, 1.0, 0.0), v3(0.0, 0.0, 1.0)].map(|v| turned([0.0, spin, 0.35], v) * (wide * 0.5));
    let faces = out.entry(SPRITE).or_default();
    for (corners, uv) in BALL.iter() {
        faces.push(PipelineQuad::new(corners.map(|c| (at + x * c.x + y * c.y + z * c.z).array()), *uv, argb));
    }
}

pub fn draw(host: &dyn ClientHost, out: &mut Batch, partial: f32) {
    let Ok(e) = EYES.lock() else { return };
    let part = f64::from(partial);
    let time = e.time as f64 + part;
    // Small before her own eyes.
    let mine = host.local_player().map(|p| p.entity().id()).filter(|_| host.camera_type() == mod_api::CameraType::FirstPerson);
    for (owner, power, was, at) in &e.seen {
        let feet = was.lerp(*at, part);
        let shade = shade(host, feet + v3(0.0, 1.0, 0.0)).max(0.5);
        let wide = (0.34 + 0.02 * f64::from(*power)) * if mine == Some(*owner) { 0.6 } else { 1.0 };
        for i in 0..ORBS {
            one(out, feet + place(i, time), time * 0.2, wide, shade);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blows_make_them_stronger_and_the_rod_most() {
        assert_eq!((harm(true, 0), harm(true, 10), harm(true, 99)), (8.0, 20.0, 20.0));
        assert_eq!((harm(false, 0), harm(false, 10)), (5.0, 10.0));
    }

    #[test]
    fn one_blow_counts_once_and_only_while_they_circle() {
        let id = 0x0EB5;
        let her = |circling| Her { me: 70_001, circling, ..Default::default() };
        STATE.lock().unwrap().by.insert(id, her(true));
        struck(70_001);
        struck(70_001);
        struck(70_002);
        assert_eq!(STATE.lock().unwrap().by[&id].power, 1);
        STATE.lock().unwrap().by.insert(id, her(false));
        struck(70_001);
        assert_eq!(STATE.lock().unwrap().by.remove(&id).unwrap().power, 0);
    }

    #[test]
    fn an_orb_is_round_and_keeps_to_its_sheet() {
        let mut b = Batch::new();
        one(&mut b, v3(3.0, 64.0, 1.0), 1.1, 0.5, 1.0);
        let quads = &b[SPRITE];
        assert_eq!(quads.len(), DOWN * ROUND);
        for q in quads {
            assert!(q.corners.iter().all(|c| ((V3::from_array(*c) - v3(3.0, 64.0, 1.0)).length() - 0.25).abs() < 1e-3));
            assert!(q.uv.iter().flatten().all(|v| (0.0..=1.0).contains(v)));
        }
    }

    #[test]
    fn a_power_item_makes_hers_stronger() {
        let id = 0x0EB6;
        empower(id, 2);
        assert!(!STATE.lock().unwrap().by.contains_key(&id), "only hers");
        STATE.lock().unwrap().by.insert(id, Her { me: 70_003, circling: true, ..Default::default() });
        empower(id, 5);
        assert_eq!(STATE.lock().unwrap().by[&id].power, 5);
        empower(id, 200);
        assert_eq!(STATE.lock().unwrap().by.remove(&id).unwrap().power, MOST);
    }

    #[test]
    fn they_keep_out_of_her_eyes() {
        for t in 0..400 {
            for i in 0..ORBS {
                let at = place(i, f64::from(t));
                assert!(at.y < 1.0 && v3(at.x, 0.0, at.z).length() > 1.4);
            }
        }
    }
}
