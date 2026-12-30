//! Seija turns things over (Lunatic's Magic page asks for each spell with its tag):
//! - Reverse Needle: needles (`signature` fires them) that turn what they hit upside down. It floats
//!   up for as long as it is, then falls back down.
//! - Turnabout: she turns herself over and falls up, and walks on the ceiling. Falls do four
//!   tenths of their harm to her, and blows nine. Cast again, she comes the right way up and floats down.
//!
//! The client draws what is turned over upside down: the server tells it who is ([`PAYLOAD`]), and
//! `mixins/turned.rs` draws them so.

use std::cell::Cell;
use std::collections::{HashMap, HashSet};
use std::sync::{LazyLock, Mutex};
use std::time::Instant;

use mod_api::{ActiveEffect, AttributeModifier, AttributeOperation, Identifier, ModifierLifetime, ServerHost, Text};

use crate::items::sound;
use crate::sdk::{Caster, SpellHost};
use crate::seiga::hunger;

pub const TURN_TAG: &str = "thkaguyamod.seija_turn";
/// To every client: the entity ids of what is upside down, one a line.
pub const PAYLOAD: &str = "thkaguyamod_native:turned";

const TURNED_TICKS: u64 = 10 * 20;
/// What is left of a fall's harm to her, and of anything else's.
const FALL_HARM: f32 = 0.4;
const HARM: f32 = 0.9;
/// A food point.
const HUNGER: i32 = 8;
/// With no ceiling this far up, she comes back.
const HIGHEST: f64 = 48.0;
const GRAVITY: &str = "minecraft:gravity";
/// Her gravity's own way up: twice itself taken off.
const OVER: f64 = -2.0;
const SCALE: &str = "minecraft:scale";
/// Too little to see, but her size is worked out again with it, and so [`size`] is asked.
const HAIR: f64 = 0.0002;
/// How long her view takes to turn, in seconds.
const ROLL: f32 = 0.35;

struct Up {
    entity: u32,
    dimension: String,
    /// Where she last stood still, up or down.
    from: f64,
    was: f64,
}

struct Down {
    entity: u32,
    ticks: u32,
}

#[derive(Default)]
struct State {
    now: u64,
    needles: HashSet<u32>,
    /// What needles turned over, and until when.
    hit: HashMap<u32, u64>,
    up: HashMap<u128, Up>,
    down: HashMap<u128, Down>,
    told: HashMap<u128, Vec<u8>>,
}

static STATE: LazyLock<Mutex<State>> = LazyLock::new(Default::default);
/// On the client: what is upside down.
static SEEN: LazyLock<Mutex<HashSet<u32>>> = LazyLock::new(Default::default);

/// These shots turn what they hit.
pub fn needles(ids: impl IntoIterator<Item = u32>) {
    if let Ok(mut s) = STATE.lock() {
        if s.needles.len() > 4096 {
            s.needles.clear();
        }
        s.needles.extend(ids);
    }
}

/// `shot` hit `victim`: a needle turns it over, unless it is already.
pub fn hit(host: &mut dyn ServerHost, shot: u32, victim: u32) {
    {
        let Ok(mut s) = STATE.lock() else { return };
        let until = s.now + TURNED_TICKS;
        if !s.needles.contains(&shot) || s.hit.contains_key(&victim) || s.up.values().any(|u| u.entity == victim) {
            return;
        }
        s.hit.insert(victim, until);
    }
    let living = host.entity(victim).and_then(|e| host.living(e));
    if let (Some(l), Some(key)) = (living, host.effect_key("minecraft:levitation")) {
        l.add_effect(host, &ActiveEffect::new(key, TURNED_TICKS as i32, 0, false, true, true));
    }
}

/// What a blow or a fall does to `victim`, of `amount`.
pub fn harm(victim: u32, kind: &str, amount: f32) -> f32 {
    let over = !matches!(kind, "minecraft:generic_kill" | "minecraft:out_of_world")
        && STATE.lock().is_ok_and(|s| s.up.values().any(|u| u.entity == victim) || s.down.values().any(|d| d.entity == victim));
    match kind {
        _ if !over => amount,
        "minecraft:fall" | "minecraft:fly_into_wall" => amount * FALL_HARM,
        _ => amount * HARM,
    }
}

fn turn(host: &mut dyn ServerHost, entity: u32, over: bool) -> bool {
    let (Some(l), Some(id)) = (host.entity(entity).and_then(|e| host.living(e)), Identifier::parse_namespaced("thkaguyamod:turned_over")) else {
        return false;
    };
    // Her gravity first: [`size`] goes by it.
    if over {
        let hair = AttributeModifier::new(id.clone(), HAIR, AttributeOperation::AddMultipliedTotal);
        let m = AttributeModifier::new(id, OVER, AttributeOperation::AddMultipliedTotal);
        let done = l.replace_attribute_modifier(host, GRAVITY, m, ModifierLifetime::Transient);
        l.replace_attribute_modifier(host, SCALE, hair, ModifierLifetime::Transient);
        done
    } else {
        let done = l.remove_attribute_modifier(host, GRAVITY, &id);
        l.remove_attribute_modifier(host, SCALE, &id);
        done
    }
}

/// Her size, worked out: turned over, her eyes are as far from the top of her as they were from
/// her feet.
pub fn size(host: &dyn mod_api::Host, event: &mut mod_api::EntitySizeEvent<'_>) {
    let up = event.entity.kind(host).is_some_and(|k| k.id(host) == "minecraft:player")
        && host.living(event.entity).and_then(|l| l.attribute_value(host, GRAVITY)).is_some_and(|g| g < 0.0);
    if up {
        event.size[2] = turned_eye(event.size[1], event.size[2]);
    }
}

fn turned_eye(height: f32, eye: f32) -> f32 {
    (height - eye).clamp(0.05, height.max(0.05))
}

/// Whether she, at `y`, has gone up too far from where she last stood still.
fn too_high(up: &mut Up, y: f64) -> bool {
    if (y - up.was).abs() < 0.01 {
        up.from = y;
    }
    up.was = y;
    y - up.from > HIGHEST
}

fn cast(host: &mut dyn ServerHost, p: &Caster) {
    let me = p.entity_id as u32;
    let was = STATE.lock().ok().and_then(|mut s| s.up.remove(&p.uuid)).is_some();
    if was {
        back(host, p, "The right way up again");
    } else if turn(host, me, true) {
        if p.game_mode != 1 {
            hunger(host, p, HUNGER);
        }
        if let Ok(mut s) = STATE.lock() {
            s.down.remove(&p.uuid);
            let y = p.position[1];
            s.up.insert(p.uuid, Up { entity: me, dimension: p.dimension.clone(), from: y, was: y });
        }
        sound(host, p, "minecraft:entity.shulker.teleport", 0.7);
        host.action_bar(p.uuid, Text::literal("Turned over: cast it again to come down"));
    }
}

/// She comes the right way up, and floats down until she lands.
fn back(host: &mut dyn ServerHost, p: &Caster, text: &str) {
    let me = p.entity_id as u32;
    turn(host, me, false);
    if let Ok(mut s) = STATE.lock() {
        s.down.insert(p.uuid, Down { entity: me, ticks: 0 });
    }
    sound(host, p, "minecraft:entity.shulker.teleport", 1.2);
    host.action_bar(p.uuid, Text::literal(text));
}

/// Each server tick.
pub fn tick(host: &mut dyn ServerHost) {
    let casters = host.casters();
    if let Ok(mut s) = STATE.lock() {
        s.now += 1;
        let now = s.now;
        s.hit.retain(|_, until| now < *until);
        let here = |id: &u128| casters.iter().any(|p| p.uuid == *id);
        s.up.retain(|id, _| here(id));
        s.down.retain(|id, _| here(id));
        s.told.retain(|id, _| here(id));
    }
    for p in &casters {
        let me = p.entity_id as u32;
        if crate::seiga::has_tag(host, me, TURN_TAG) {
            if let Some(e) = host.entity(me) {
                let _ = e.remove_tag(host, TURN_TAG);
            }
            cast(host, p);
        }
        // A new body or another world: she starts the right way up.
        let ends = STATE.lock().ok().and_then(|mut s| {
            let up = s.up.get_mut(&p.uuid)?;
            let gone = up.entity != me || up.dimension != p.dimension || p.health <= 0.0;
            (gone || too_high(up, p.position[1])).then(|| {
                s.up.remove(&p.uuid);
                gone
            })
        });
        if let Some(gone) = ends {
            back(host, p, if gone { "The right way up again" } else { "No ceiling to stand on" });
        }
        float(host, p);
    }
    tell(host);
}

fn float(host: &mut dyn ServerHost, p: &Caster) {
    let me = p.entity_id as u32;
    let ticks = {
        let Ok(mut s) = STATE.lock() else { return };
        let Some(d) = s.down.get_mut(&p.uuid) else { return };
        d.ticks += 1;
        d.ticks
    };
    let Some(e) = host.entity(me) else { return };
    let landed = ticks > 5 && (e.on_ground(host) == Some(true) || e.is_in_water(host) == Some(true));
    if landed || ticks > 20 * 60 || p.health <= 0.0 {
        if let Ok(mut s) = STATE.lock() {
            s.down.remove(&p.uuid);
        }
    } else if ticks % 10 == 1
        && let (Some(l), Some(key)) = (host.living(e), host.effect_key("minecraft:slow_falling"))
    {
        // Runs out by itself, so a potion of hers is left as it is.
        l.add_effect(host, &ActiveEffect::new(key, 30, 0, false, false, true));
    }
}

/// Tells every client what is upside down, when that changes.
fn tell(host: &mut dyn ServerHost) {
    let bytes = {
        let Ok(s) = STATE.lock() else { return };
        let mut ids: Vec<u32> = s.hit.keys().copied().chain(s.up.values().map(|u| u.entity)).collect();
        ids.sort_unstable();
        ids.dedup();
        crate::eye::encode_ids(&ids)
    };
    for player in host.players().server_players() {
        let news = STATE.lock().is_ok_and(|s| s.told.get(&player.uuid()).map_or(!bytes.is_empty(), |t| *t != bytes));
        if news {
            let _ = player.send_payload(host, &mod_api::PayloadId(PAYLOAD.into()), mod_api::PayloadBytes(bytes.clone()));
            if let Ok(mut s) = STATE.lock() {
                s.told.insert(player.uuid(), bytes.clone());
            }
        }
    }
}

pub fn forget() {
    if let Ok(mut s) = STATE.lock() {
        *s = State::default();
    }
    if let Ok(mut s) = SEEN.lock() {
        s.clear();
    }
}

/// On her own client: whether she is turned over, since when, and how far her view had rolled then.
static VIEW: Mutex<Option<(bool, Instant, f32)>> = Mutex::new(None);

/// How far a view that had rolled `from` (0 upright, 1 upside down) has, `secs` after it began to go
/// `over` or back: evenly, eased at both ends.
fn rolled(over: bool, from: f32, secs: f32) -> f32 {
    let t = (secs / ROLL).clamp(0.0, 1.0);
    let t = t * t * (3.0 - 2.0 * t);
    from + (f32::from(u8::from(over)) - from) * t
}

fn view() -> f32 {
    let v = VIEW.lock().ok().and_then(|v| *v);
    v.map_or(0.0, |(over, since, from)| rolled(over, from, since.elapsed().as_secs_f32()))
}

/// How far her own view is rolled over, in radians.
pub fn roll() -> f32 {
    view() * std::f32::consts::PI
}

/// Whether she sees the world upside down: her mouse and strafing go the way she sees it.
pub fn flipped() -> bool {
    view() > 0.5
}

/// Each client tick: whether she herself is turned over.
pub fn client_tick(host: &dyn mod_api::ClientHost) {
    let own = host.local_player().is_some_and(|p| over(p.entity().id()));
    let from = view();
    if let Ok(mut v) = VIEW.lock()
        && v.map_or(own, |(was, ..)| was != own)
    {
        *v = Some((own, Instant::now(), from));
    }
}

pub fn client_clear() {
    if let Ok(mut v) = VIEW.lock() {
        *v = None;
    }
    if let Ok(mut s) = SEEN.lock() {
        s.clear();
    }
}

pub fn receive(bytes: &[u8]) {
    if let (Some(ids), Ok(mut s)) = (crate::eye::decode_ids(bytes), SEEN.lock()) {
        *s = ids;
    }
}

/// On the client: what is drawn upside down.
pub fn seen() -> HashSet<u32> {
    SEEN.lock().map(|s| s.clone()).unwrap_or_default()
}

/// Whether the client draws `id` upside down.
pub fn over(id: u32) -> bool {
    SEEN.lock().is_ok_and(|s| s.contains(&id))
}

thread_local! {
    static DRAWING: Cell<bool> = const { Cell::new(false) };
}

/// True when the frame isn't being drawn with them turned over yet.
pub fn start_drawing() -> bool {
    !DRAWING.replace(true)
}

pub fn stop_drawing() {
    DRAWING.set(false);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn her_view_rolls_over_and_back() {
        assert!(rolled(true, 0.0, 0.0) < 1e-6 && (rolled(true, 0.0, 9.0) - 1.0).abs() < 1e-6);
        assert!((rolled(true, 0.0, ROLL / 2.0) - 0.5).abs() < 1e-6);
        // Back from halfway.
        assert!((rolled(false, 0.5, 0.0) - 0.5).abs() < 1e-6 && rolled(false, 0.5, ROLL) < 1e-6);
    }

    #[test]
    fn turned_over_her_eyes_are_low() {
        assert!((turned_eye(1.8, 1.62) - 0.18).abs() < 1e-5);
        assert!((turned_eye(1.8, turned_eye(1.8, 1.62)) - 1.62).abs() < 1e-5);
    }

    #[test]
    fn she_walks_any_ceiling_but_not_the_sky() {
        let mut up = Up { entity: 1, dimension: String::new(), from: 64.0, was: 64.0 };
        assert!(!too_high(&mut up, 100.0));
        assert!(!too_high(&mut up, 110.0));
        // A ceiling holds her there, so the next one counts from it.
        assert!(!too_high(&mut up, 110.0));
        assert!(!too_high(&mut up, 150.0));
        assert!(too_high(&mut up, 158.5));
    }

    #[test]
    fn falls_do_four_tenths_and_blows_nine_to_her_alone_and_a_kill_kills() {
        STATE.lock().unwrap().up.insert(7, Up { entity: 9071, dimension: String::new(), from: 0.0, was: 0.0 });
        assert_eq!(harm(9071, "minecraft:fall", 10.0), 4.0);
        assert_eq!(harm(9071, "minecraft:player_attack", 5.0), 4.5);
        assert_eq!(harm(9071, "minecraft:generic_kill", 10.0), 10.0);
        assert_eq!(harm(9072, "minecraft:fall", 10.0), 10.0);
    }
}
