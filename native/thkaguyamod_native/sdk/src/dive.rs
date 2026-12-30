//! Suwako's swim through the ground (Lunatic tags her while she is at it): the top layer of natural
//! ground is no wall to her, so she sinks a block into it and goes through it fast, as in water with
//! Dolphin's Grace. Each side opens the same blocks for itself: the server for its check of her
//! moves, her own client for the moves. It costs what a broom does at mastery IV. Everyone is told who is at it, and
//! draws her swimming at the top of the ground (`mixins/turned.rs`).

use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{LazyLock, Mutex};

use mod_api::{ActiveEffect, AttributeModifier, AttributeOperation, ClientHost, Host, Identifier, LevelRef, ModifierLifetime, ServerHost, Text};

use crate::items::sound;
use crate::sdk::{Caster, SpellHost};
use crate::vec::{V3, v3};

const TAG: &str = "thkaguyamod.suwako_dive";
pub const PAYLOAD: &str = "thkaguyamod_native:dive";
pub const SWIMMERS: &str = "thkaguyamod_native:swimmers";
/// A tenth of a level for every six seconds she moves.
const LEVELS: f32 = 0.1 / 120.0;
const SPEED: f64 = 1.0;
const STEP: f64 = 0.55;
const STATS: [(&str, &str, f64, AttributeOperation); 2] = [
    ("minecraft:movement_speed", "thkaguyamod:dive_speed", SPEED, AttributeOperation::AddMultipliedTotal),
    ("minecraft:step_height", "thkaguyamod:dive_step", STEP, AttributeOperation::AddValue),
];
/// Columns on each side of her that are open.
const WIDE: i32 = 3;
/// Ticks out of the ground before she is slow again: a leap is no stop.
const LEAP: u32 = 12;

/// Whether a block is ground by nature, that she can swim in: nothing anyone builds a wall of.
pub fn ground(id: &str) -> bool {
    let name = id.split('[').next().unwrap_or(id);
    let name = name.strip_prefix("minecraft:").unwrap_or(name);
    const WHOLE: [&str; 30] = [
        "stone", "granite", "diorite", "andesite", "deepslate", "tuff", "calcite", "dirt", "coarse_dirt", "rooted_dirt",
        "grass_block", "podzol", "mycelium", "dirt_path", "farmland", "mud", "clay", "gravel", "sand", "red_sand", "sandstone",
        "red_sandstone", "snow_block", "moss_block", "pale_moss_block", "netherrack", "basalt", "blackstone", "end_stone",
        "packed_mud",
    ];
    WHOLE.contains(&name) || name.ends_with("terracotta") && !name.contains("glazed") || name.ends_with("_ore") || name.ends_with("_nylium") || matches!(name, "soul_sand" | "soul_soil" | "dripstone_block" | "muddy_mangrove_roots" | "infested_stone" | "infested_deepslate")
}

/// The blocks open about someone whose feet are at `feet`: natural ground with nothing on it, and
/// something under it, so she never falls through a floor.
fn open(block: impl Fn([i32; 3]) -> Option<String>, feet: V3) -> Vec<[f64; 6]> {
    let (fx, fy, fz) = (feet.x.floor() as i32, (feet.y + 0.01).floor() as i32, feet.z.floor() as i32);
    let clear = |at: [i32; 3]| block(at).is_some_and(|b| crate::passable(&b));
    let mut out = Vec::new();
    for x in fx - WIDE..=fx + WIDE {
        for z in fz - WIDE..=fz + WIDE {
            let mut above = clear([x, fy + 3, z]);
            for y in (fy - 1..=fy + 2).rev() {
                let Some(id) = block([x, y, z]) else { break };
                let free = crate::passable(&id);
                if above && !free && ground(&id) && block([x, y - 1, z]).is_some_and(|b| !crate::passable(&b)) && out.len() < 64 {
                    let at = [x, y, z].map(f64::from);
                    out.push([at[0], at[1], at[2], at[0] + 1.0, at[1] + 1.0, at[2] + 1.0]);
                }
                above = free;
            }
        }
    }
    out
}

/// The top of the open ground her body is in, if it is.
fn within(boxes: &[[f64; 6]], feet: V3) -> Option<f64> {
    const HALF: f64 = 0.3;
    boxes
        .iter()
        .filter(|b| feet.x + HALF > b[0] && feet.x - HALF < b[3] && feet.z + HALF > b[2] && feet.z - HALF < b[5] && feet.y < b[4] - 0.01 && feet.y + 0.9 > b[1])
        .map(|b| b[4])
        .max_by(f64::total_cmp)
}

fn around(host: &dyn Host, level: LevelRef, feet: V3) -> Vec<[f64; 6]> {
    open(|at| crate::sdk::block_id(host, level, at), feet)
}

// ---- On the server ----

struct Dive {
    entity: u32,
    was: V3,
    /// Ticks since she was last in the ground.
    out: u32,
    fast: bool,
    ticks: u32,
}

static DIVES: LazyLock<Mutex<HashMap<u128, Dive>>> = LazyLock::new(Default::default);
/// Who everyone was last told is swimming, and ticks since.
static TOLD: Mutex<(Vec<u32>, u32)> = Mutex::new((Vec::new(), 0));

/// Tells everyone who swims: as that changes, and now and then for who has just come.
fn tell_all(host: &mut dyn ServerHost, mut now: Vec<u32>) {
    now.sort_unstable();
    {
        let Ok(mut t) = TOLD.lock() else { return };
        t.1 += 1;
        if t.0 == now && (now.is_empty() || t.1 < 20) {
            return;
        }
        *t = (now.clone(), 0);
    }
    let bytes = crate::eye::encode_ids(&now);
    for p in host.players().server_players() {
        let _ = p.send_payload(host, &mod_api::PayloadId(SWIMMERS.into()), mod_api::PayloadBytes(bytes.clone()));
    }
}

fn tell(host: &mut dyn ServerHost, uuid: u128, on: bool) {
    if let Some(p) = host.players().server_players().into_iter().find(|p| p.uuid() == uuid) {
        let _ = p.send_payload(host, &mod_api::PayloadId(PAYLOAD.into()), mod_api::PayloadBytes(vec![u8::from(on)]));
    }
}

fn stats(host: &mut dyn ServerHost, entity: u32, on: bool) {
    let Some(living) = host.entity(entity).and_then(|e| host.living(e)) else { return };
    for (stat, id, amount, how) in STATS {
        let Some(id) = Identifier::parse_namespaced(id) else { continue };
        if on {
            let _ = living.replace_attribute_modifier(host, stat, AttributeModifier::new(id, amount, how), ModifierLifetime::Transient);
        } else {
            let _ = living.remove_attribute_modifier(host, stat, &id);
        }
    }
}

/// Up out of the ground, and the ground is shut.
fn surface(host: &mut dyn ServerHost, p: &Caster) {
    let Some(e) = host.entity(p.entity_id as u32) else { return };
    let feet = V3::from_array(p.position);
    if let Some(top) = host.level(&p.dimension).map(|l| around(&*host, l, feet)).and_then(|b| within(&b, feet)) {
        let _ = e.teleport_to(host, [feet.x, top + 0.01, feet.z], None);
    }
    let _ = e.set_collision_exclusions(host, &[]);
    stats(host, p.entity_id as u32, false);
    tell(host, p.uuid, false);
}

fn dive(host: &mut dyn ServerHost, p: &Caster, mut d: Dive) -> Option<Dive> {
    let e = host.entity(p.entity_id as u32)?;
    let level = host.level(&p.dimension)?;
    let feet = V3::from_array(p.position);
    let boxes = around(&*host, level, feet);
    let _ = e.set_collision_exclusions(host, &boxes);
    let inside = within(&boxes, feet).is_some();
    d.ticks += 1;
    d.out = if inside { 0 } else { d.out.saturating_add(1) };
    let moved = v3(feet.x - d.was.x, 0.0, feet.z - d.was.z).length() > 0.03;
    d.was = feet;
    let fast = d.out < LEAP;
    if fast != d.fast {
        stats(host, p.entity_id as u32, fast);
        d.fast = fast;
    }
    if d.ticks % 20 == 1
        && let (Some(l), Some(key)) = (host.living(e), host.effect_key("minecraft:dolphins_grace"))
    {
        l.add_effect(host, &ActiveEffect::new(key, 45, 0, true, false, true));
    }
    if inside {
        let _ = e.reset_fall_distance(host);
        if moved {
            if d.ticks % 7 == 0 {
                sound(host, p, "minecraft:block.rooted_dirt.break", 0.8);
            }
            if p.game_mode != 1 {
                if !crate::gun::pay(host, p, LEVELS) {
                    let _ = e.remove_tag(host, TAG);
                    host.action_bar(p.uuid, Text::literal("Needs experience or VEXP"));
                    return None;
                }
                // Saturation, as sprinting costs it.
                if d.ticks % 40 == 0 {
                    crate::seiga::hunger(host, p, 1);
                }
            }
        }
    }
    Some(d)
}

/// Each server tick.
pub fn tick(host: &mut dyn ServerHost) {
    let mut old = DIVES.lock().map(|mut d| std::mem::take(&mut *d)).unwrap_or_default();
    let mut new = HashMap::new();
    for p in host.casters() {
        let me = p.entity_id as u32;
        let had = old.remove(&p.uuid);
        if p.health > 0.0 && p.game_mode != 3 && crate::seiga::has_tag(host, me, TAG) {
            // A new body, or a new world, has nothing of the last.
            let d = match had {
                Some(d) if d.entity == me => d,
                _ => {
                    tell(host, p.uuid, true);
                    Dive { entity: me, was: V3::from_array(p.position), out: LEAP, fast: false, ticks: 0 }
                }
            };
            match dive(host, &p, d) {
                Some(d) => {
                    new.insert(p.uuid, d);
                }
                None => surface(host, &p),
            }
        } else if had.is_some() {
            surface(host, &p);
        }
    }
    tell_all(host, new.values().filter(|d| d.fast).map(|d| d.entity).collect());
    if let Ok(mut d) = DIVES.lock() {
        *d = new;
    }
}

pub fn forget() {
    if let Ok(mut d) = DIVES.lock() {
        d.clear();
    }
    if let Ok(mut t) = TOLD.lock() {
        *t = (Vec::new(), 0);
    }
    client_clear();
}

// ---- On her own client ----

static MINE: AtomicBool = AtomicBool::new(false);
static OPEN: AtomicBool = AtomicBool::new(false);

/// Who swims, and how far each is into the pose: a tick ago and now.
#[derive(Default)]
struct Swim {
    who: HashSet<u32>,
    amount: HashMap<u32, (f32, f32)>,
}

static SWIM: LazyLock<Mutex<Swim>> = LazyLock::new(Default::default);
/// How far up from her feet she is drawn: she lies half out of the ground.
const RAISED: f64 = 0.75;

impl Swim {
    /// As the game's own `updateSwimAmount`.
    fn tick(&mut self) {
        for id in &self.who {
            self.amount.entry(*id).or_default();
        }
        for (id, a) in &mut self.amount {
            a.0 = a.1;
            a.1 = if self.who.contains(id) { (a.1 + 0.09).min(1.0) } else { (a.1 - 0.09).max(0.0) };
        }
        self.amount.retain(|_, a| a.0 > 0.0 || a.1 > 0.0);
    }
}

pub fn receive_swimmers(bytes: &[u8]) {
    if let (Some(ids), Ok(mut s)) = (crate::eye::decode_ids(bytes), SWIM.lock()) {
        s.who = ids;
    }
}

/// For the drawing: each swimmer, how far into the pose a tick ago and now, and how far up for each.
pub fn swimmers() -> Vec<(u32, [f32; 2], [f64; 2])> {
    let Ok(s) = SWIM.lock() else { return Vec::new() };
    s.amount.iter().map(|(id, a)| (*id, [a.0, a.1], [a.0, a.1].map(|a| f64::from(a) * RAISED))).collect()
}

pub fn receive(bytes: &[u8]) {
    MINE.store(bytes == [1], Ordering::Relaxed);
}

pub fn client_clear() {
    MINE.store(false, Ordering::Relaxed);
    if let Ok(mut s) = SWIM.lock() {
        *s = Default::default();
    }
}

/// After her client's tick: the ground open for the next.
pub fn client_tick(host: &mut dyn ClientHost) {
    if let Ok(mut s) = SWIM.lock() {
        s.tick();
    }
    if MINE.load(Ordering::Relaxed) {
        let Some(e) = host.local_player().map(|p| p.entity()) else { return };
        let (Some(at), Some(level)) = (e.position(&*host), e.level(&*host)) else { return };
        let boxes = around(&*host, level, V3::from_array(at));
        let _ = host.set_collision_exclusions(&boxes);
        OPEN.store(true, Ordering::Relaxed);
    } else if OPEN.swap(false, Ordering::Relaxed) {
        let _ = host.set_collision_exclusions(&[]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Grass at 63 on dirt, a one-block step up at x 3, a plank floor at x -2 and a roof of dirt at z 3.
    fn land([x, y, z]: [i32; 3]) -> Option<String> {
        let top = if x >= 3 { 64 } else { 63 };
        let id = match y {
            _ if z == 3 && y == 66 => "minecraft:dirt",
            _ if y > top => "minecraft:air",
            _ if x == -2 && y == top => "minecraft:oak_planks",
            _ if y == top => "minecraft:grass_block[snowy=false]",
            _ => "minecraft:dirt",
        };
        Some(id.into())
    }

    #[test]
    fn only_the_top_of_the_ground_opens() {
        for feet in [v3(0.5, 64.0, 0.5), v3(0.5, 63.0, 0.5)] {
            let b = open(land, feet);
            assert!(b.iter().all(|b| b[1] == if b[0] >= 3.0 { 64.0 } else { 63.0 }), "{b:?}");
            assert!(b.iter().all(|b| b[0] != -2.0), "no floor of planks");
            assert_eq!(b.len(), 42, "no hole in a roof either");
        }
        assert_eq!(within(&open(land, v3(0.5, 63.0, 0.5)), v3(0.5, 63.0, 0.5)), Some(64.0));
        assert_eq!(within(&open(land, v3(0.5, 64.0, 0.5)), v3(0.5, 64.0, 0.5)), None);
    }

    #[test]
    fn she_lies_down_and_gets_up_smoothly() {
        let mut s = Swim { who: HashSet::from([4]), ..Swim::default() };
        s.tick();
        assert_eq!(s.amount[&4], (0.0, 0.09));
        (0..20).for_each(|_| s.tick());
        assert_eq!(s.amount[&4], (1.0, 1.0));
        s.who.clear();
        s.tick();
        assert!(s.amount[&4].1 < 1.0);
        (0..20).for_each(|_| s.tick());
        assert!(s.amount.is_empty());
    }

    #[test]
    fn a_thin_floor_stays_shut() {
        let thin = |[_, y, _]: [i32; 3]| Some(if y == 63 { "minecraft:stone" } else { "minecraft:air" }.to_owned());
        assert!(open(thin, v3(0.5, 64.0, 0.5)).is_empty());
        assert!(ground("minecraft:iron_ore") && ground("minecraft:red_terracotta"));
        assert!(!ground("minecraft:stone_bricks") && !ground("minecraft:cobblestone") && !ground("minecraft:bedrock"));
    }
}
