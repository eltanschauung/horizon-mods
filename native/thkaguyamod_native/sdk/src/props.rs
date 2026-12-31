//! What the server tells every client to draw that is neither shot nor entity: Murasa's anchor on
//! its chain, Yuyuko's cherry tree, Nitori's summoned cells, Youmu's phantom half, Suwako's ring and
//! stone frog, Tenshi's drill and Iku's ribbon. The tree is only drawn: no block of the world is touched.

use std::collections::HashMap;
use std::sync::{LazyLock, Mutex};

use mod_api::{
    ClientHost, Identifier, LightCoords, LightLayer, ModelInstance, ModelRef, Overlay, ParticleKey, ParticleOptions, ServerHost, WorldDepth, WorldDrawContext, WorldLine,
    WorldQuad,
};

use crate::rt::cross;
use crate::sdk::SpellHost;
use crate::vec::{V3, v3};

pub const PAYLOAD: &str = "thkaguyamod_native:props";
const ANCHOR_MODEL: &str = "thkaguyamod:item/murasa_anchor";
const LOG_MODEL: &str = "minecraft:block/cherry_log";
const LEAF_MODEL: &str = "minecraft:block/cherry_leaves";
const CELL_MODEL: &str = "thkaguyamod:block/orange_kappa_cell";
const RING_MODEL: &str = "thkaguyamod:item/suwako_iron_ring";
const FROG_MODEL: &str = "thkaguyamod:item/stone_frog";
const DRILL_MODEL: &str = "thkaguyamod:item/tenshi_keystone_drill";
const KNIFE_MODEL: &str = "thkaguyamod:item/sakuya_knife_thrown";
const ALLOY_MODEL: &str = "thkaguyamod_native:block/thrown_kappa_alloy";
/// A turret's base with its cell, the head that turns on it and the gun that tips in that, by level.
const TURRETS: [[&str; 3]; 4] = [
    ["thkaguyamod_native:block/turret_1_base", "thkaguyamod_native:block/turret_1_head", "thkaguyamod_native:block/turret_1_gun"],
    ["thkaguyamod_native:block/turret_2_base", "thkaguyamod_native:block/turret_2_head", "thkaguyamod_native:block/turret_2_gun"],
    ["thkaguyamod_native:block/turret_3_base", "thkaguyamod_native:block/turret_3_head", "thkaguyamod_native:block/turret_3_gun"],
    ["thkaguyamod_native:block/turret_4_base", "thkaguyamod_native:block/turret_4_head", "thkaguyamod_native:block/turret_4_gun"],
];
const ALONE: [&str; 9] = [KNIFE_MODEL, ANCHOR_MODEL, LOG_MODEL, LEAF_MODEL, CELL_MODEL, RING_MODEL, FROG_MODEL, DRILL_MODEL, ALLOY_MODEL];

pub fn models() -> impl Iterator<Item = &'static str> {
    ALONE.into_iter().chain(TURRETS.into_iter().flatten())
}

/// How big turrets are drawn; how far under their model's zero they stand, on their cell; and the
/// height of each one's gun in its model, in sixteenths.
const TURRET_SCALE: f64 = 0.75;
const TURRET_FOOT: f64 = 10.0;
const GUNS: [f64; 4] = [7.5, 8.5, 12.0, 10.0];

/// How high over the ground a turret's gun is.
pub fn muzzle(level: usize) -> f64 {
    (GUNS[level.min(3)] + TURRET_FOOT) / 16.0 * TURRET_SCALE
}

/// What needs no more than a place and a way.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Thing {
    /// Suwako's, spinning flat.
    Ring,
    /// It stands on `at` and looks along `way`.
    Frog,
    /// Its point goes along `way`.
    Drill,
    /// From its owner's hand to `at`; `way` is how far its middle bows out.
    Whip,
    /// Reimu's, circling her: `orbs` draws them, and `way.x` is what they have gathered.
    Orbs,
    /// Nitori's Kappa Alloy, thrown.
    Alloy,
    /// Her turrets, one a level. Each stands on `at` and aims along `way`; one longer than a block
    /// is its laser too.
    Turret1,
    Turret2,
    Turret3,
    Turret4,
}

impl Thing {
    pub fn turret(level: usize) -> Self {
        [Self::Turret1, Self::Turret2, Self::Turret3, Self::Turret4][level.min(3)]
    }

    fn level(self) -> Option<usize> {
        (0..4).find(|i| Self::turret(*i) == self)
    }
}

const THINGS: [Thing; 10] = [
    Thing::Ring,
    Thing::Frog,
    Thing::Drill,
    Thing::Whip,
    Thing::Orbs,
    Thing::Alloy,
    Thing::Turret1,
    Thing::Turret2,
    Thing::Turret3,
    Thing::Turret4,
];

/// The particles the weapons here puff, found once as the mod starts.
const PUFFS: [&str; 7] = ["minecraft:poof", "minecraft:crit", "minecraft:lava", "minecraft:flame", "minecraft:gust", "minecraft:electric_spark", "minecraft:cloud"];
static PUFF: LazyLock<Mutex<HashMap<&'static str, ParticleKey>>> = LazyLock::new(Default::default);

pub fn register(r: &mut dyn mod_api::Registrar) {
    if let Ok(mut p) = PUFF.lock() {
        for id in PUFFS {
            p.insert(id, r.particle_key(id));
        }
    }
}

/// `count` of a particle about `at`.
pub fn puff(host: &mut dyn ServerHost, dimension: &str, id: &str, at: V3, spread: f64, speed: f64, count: i32) {
    let key = PUFF.lock().ok().and_then(|p| p.get(id).cloned());
    if let (Some(level), Some(key)) = (host.level(dimension), key) {
        level.send_particles(host, &ParticleOptions::simple(key), None, at.array(), [spread; 3], speed, count);
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Drawn {
    Anchor { owner: u32, at: V3, way: V3 },
    /// Its trunk stands on the block at `at`.
    Tree { owner: u32, at: V3 },
    /// `beam`: from it to what its laser strikes now, or nothing.
    Cell { owner: u32, at: V3, beam: V3 },
    /// `way`: how it flew this tick.
    Ghost { owner: u32, at: V3, way: V3 },
    Thing { what: Thing, owner: u32, at: V3, way: V3 },
}

fn encode(what: &[Drawn]) -> Vec<u8> {
    let mut out = Vec::new();
    for d in what {
        let (kind, owner, at, way) = match *d {
            Drawn::Anchor { owner, at, way } => (1u8, owner, at, way),
            Drawn::Tree { owner, at } => (2, owner, at, V3::ZERO),
            Drawn::Cell { owner, at, beam } => (3, owner, at, beam),
            Drawn::Ghost { owner, at, way } => (4, owner, at, way),
            Drawn::Thing { what, owner, at, way } => (5 + what as u8, owner, at, way),
        };
        out.push(kind);
        out.extend(owner.to_le_bytes());
        for v in at.array() {
            out.extend(v.to_le_bytes());
        }
        for v in way.array() {
            out.extend((v as f32).to_le_bytes());
        }
    }
    out
}

const RECORD: usize = 1 + 4 + 24 + 12;

fn decode(bytes: &[u8]) -> Option<Vec<Drawn>> {
    if bytes.len() % RECORD != 0 || bytes.len() > RECORD * 512 {
        return None;
    }
    bytes
        .chunks_exact(RECORD)
        .map(|r| {
            let owner = u32::from_le_bytes(r[1..5].try_into().ok()?);
            let f = |i: usize| Some(f64::from_le_bytes(r[5 + 8 * i..13 + 8 * i].try_into().ok()?));
            let g = |i: usize| Some(f64::from(f32::from_le_bytes(r[29 + 4 * i..33 + 4 * i].try_into().ok()?)));
            let (at, way) = (v3(f(0)?, f(1)?, f(2)?), v3(g(0)?, g(1)?, g(2)?));
            if !at.array().iter().chain(&way.array()).all(|v| v.is_finite()) {
                return None;
            }
            match r[0] {
                1 => Some(Drawn::Anchor { owner, at, way }),
                2 => Some(Drawn::Tree { owner, at }),
                3 => Some(Drawn::Cell { owner, at, beam: way }),
                4 => Some(Drawn::Ghost { owner, at, way }),
                n => THINGS.get(usize::from(n).checked_sub(5)?).map(|what| Drawn::Thing { what: *what, owner, at, way }),
            }
        })
        .collect()
}

/// What each player was last told.
static TOLD: LazyLock<Mutex<HashMap<u128, Vec<u8>>>> = LazyLock::new(Default::default);

/// Tells each player what stands in their dimension, when that changes.
pub fn tell(host: &mut dyn ServerHost, drawn: &[(String, Drawn)]) {
    let quiet = drawn.is_empty() && TOLD.lock().is_ok_and(|t| t.values().all(Vec::is_empty));
    if quiet {
        return;
    }
    let players = host.players().server_players();
    let casters = host.casters();
    if let Ok(mut t) = TOLD.lock() {
        t.retain(|id, _| players.iter().any(|p| p.uuid() == *id));
    }
    for p in players {
        let Some(dimension) = casters.iter().find(|c| c.uuid == p.uuid()).map(|c| c.dimension.clone()) else { continue };
        let here: Vec<Drawn> = drawn.iter().filter(|(d, _)| *d == dimension).map(|(_, w)| *w).collect();
        let bytes = encode(&here);
        let news = TOLD.lock().is_ok_and(|t| t.get(&p.uuid()).map_or(!bytes.is_empty(), |b| *b != bytes));
        if news {
            let _ = p.send_payload(host, &mod_api::PayloadId(PAYLOAD.into()), mod_api::PayloadBytes(bytes.clone()));
            if let Ok(mut t) = TOLD.lock() {
                t.insert(p.uuid(), bytes);
            }
        }
    }
}

pub fn forget() {
    if let Ok(mut t) = TOLD.lock() {
        t.clear();
    }
    clear();
}

// ---- On the client ----

struct Seen {
    owner: u32,
    was: V3,
    at: V3,
    way: V3,
    hand: Option<(V3, V3)>,
}

#[derive(Default)]
struct Eyes {
    news: Option<Vec<Drawn>>,
    anchors: Vec<Seen>,
    trees: Vec<V3>,
    cells: Vec<Seen>,
    ghosts: Vec<Seen>,
    things: Vec<(Thing, Seen, V3)>,
    turned: f32,
    models: HashMap<&'static str, ModelRef>,
}

static EYES: LazyLock<Mutex<Eyes>> = LazyLock::new(Default::default);

pub fn receive(bytes: &[u8]) {
    if let (Some(d), Ok(mut e)) = (decode(bytes), EYES.lock()) {
        e.news = Some(d);
    }
}

pub fn clear() {
    if let Ok(mut e) = EYES.lock() {
        e.news = None;
        e.anchors.clear();
        e.trees.clear();
        e.cells.clear();
        e.ghosts.clear();
        e.things.clear();
    }
}

pub fn baked(host: &dyn ClientHost) {
    let Ok(mut e) = EYES.lock() else { return };
    e.models.clear();
    for id in models() {
        if let Some(name) = Identifier::parse_namespaced(id)
            && let Ok(model) = host.render_assets().model(&name)
        {
            e.models.insert(id, model);
        }
    }
}

pub fn client_tick(host: &dyn ClientHost) {
    let Ok(mut e) = EYES.lock() else { return };
    e.turned = (e.turned + 0.06) % std::f32::consts::TAU;
    for a in &mut e.anchors {
        a.was = a.at;
    }
    for c in &mut e.cells {
        c.was = c.at;
    }
    for g in &mut e.ghosts {
        g.was = g.at;
    }
    for (_, t, was) in &mut e.things {
        t.was = t.at;
        *was = t.way;
    }
    if let Some(news) = e.news.take() {
        let old = std::mem::take(&mut e.anchors);
        let cells = std::mem::take(&mut e.cells);
        let ghosts = std::mem::take(&mut e.ghosts);
        let things = std::mem::take(&mut e.things);
        e.trees.clear();
        for d in news {
            match d {
                Drawn::Anchor { owner, at, way } => {
                    let before = old.iter().find(|o| o.owner == owner);
                    e.anchors.push(Seen { owner, was: before.map_or(at, |o| o.at), at, way, hand: before.and_then(|o| o.hand) });
                }
                Drawn::Tree { at, .. } => e.trees.push(at),
                Drawn::Cell { owner, at, beam } => {
                    let was = cells.iter().find(|o| o.owner == owner).map_or(at, |o| o.at);
                    e.cells.push(Seen { owner, was, at, way: beam, hand: None });
                }
                Drawn::Ghost { owner, at, way } => {
                    let was = ghosts.iter().find(|o| o.owner == owner).map_or(at, |o| o.at);
                    e.ghosts.push(Seen { owner, was, at, way, hand: None });
                }
                Drawn::Thing { what, owner, at, way } => {
                    // One that was far off a moment ago is another.
                    let before = things.iter().find(|(w, s, _)| *w == what && s.owner == owner && (s.at - at).length() < 8.0);
                    let (was, turned) = before.map_or((at, way), |(_, s, _)| (s.at, s.way));
                    e.things.push((what, Seen { owner, was, at, way, hand: before.and_then(|b| b.1.hand) }, turned));
                }
            }
        }
    }
    let e = &mut *e;
    let whips = e.things.iter_mut().filter(|t| t.0 == Thing::Whip).map(|t| &mut t.1);
    for a in e.anchors.iter_mut().chain(whips) {
        let now = host.entity(a.owner).and_then(|p| {
            let at = V3::from_array(p.position(host)?);
            let yaw = f64::from(p.rotation(host)?[0]).to_radians();
            let up = p.eye_height(host).unwrap_or(1.5) * 0.65;
            // Her right hand, a little ahead of her.
            Some(at + v3(-yaw.cos() * 0.35 - yaw.sin() * 0.3, up, -yaw.sin() * 0.35 + yaw.cos() * 0.3))
        });
        a.hand = now.map(|n| (a.hand.map_or(n, |h| h.1), n));
    }
}

const SCALE: f64 = 0.7;
/// The model's middle line, and how far up it the point at `at` is, in blocks of its own.
const PIVOT: V3 = V3 { x: 0.5, y: 0.2, z: 0.9375 };
const RING: f64 = 1.5;

/// The anchor's turn: its crown goes the way it was thrown, its ring trails.
fn turn(way: V3) -> [f32; 12] {
    let y = if way.length() > 1e-6 { -way.normalize() } else { v3(0.0, 1.0, 0.0) };
    let aside = if y.y.abs() < 0.95 { v3(0.0, 1.0, 0.0) } else { v3(1.0, 0.0, 0.0) };
    let x = cross(aside, y).normalize();
    let z = cross(x, y);
    let row = |a: f64, b: f64, c: f64| {
        let t = -(a * PIVOT.x + b * PIVOT.y + c * PIVOT.z) * SCALE;
        [(a * SCALE) as f32, (b * SCALE) as f32, (c * SCALE) as f32, t as f32]
    };
    let mut out = [0.0; 12];
    for (i, r) in [row(x.x, y.x, z.x), row(x.y, y.y, z.y), row(x.z, y.z, z.z)].into_iter().enumerate() {
        out[4 * i..4 * i + 4].copy_from_slice(&r);
    }
    out
}

/// A model with its own axes laid along `x`, `y` and `z`, and its point `pivot` on the place it is drawn at.
fn laid(x: V3, y: V3, z: V3, pivot: V3, scale: f64) -> [f32; 12] {
    let row = |a: f64, b: f64, c: f64| [a, b, c, -(a * pivot.x + b * pivot.y + c * pivot.z)].map(|v| (v * scale) as f32);
    let mut out = [0.0; 12];
    for (i, r) in [row(x.x, y.x, z.x), row(x.y, y.y, z.y), row(x.z, y.z, z.z)].into_iter().enumerate() {
        out[4 * i..4 * i + 4].copy_from_slice(&r);
    }
    out
}

/// The knife's point in its picture, which it lies across from corner to corner.
const POINT: V3 = V3 { x: 0.86, y: 0.86, z: 0.5 };

/// A thrown knife: its point leads along `way`, its flat side half up so it shows from behind.
fn knife(way: V3) -> [f32; 12] {
    let a = if way.length() > 1e-6 { way.normalize() } else { v3(0.0, -1.0, 0.0) };
    let side = cross(if a.y.abs() < 0.95 { v3(0.0, 1.0, 0.0) } else { v3(1.0, 0.0, 0.0) }, a).normalize();
    let half = std::f64::consts::FRAC_1_SQRT_2;
    let b = (side + cross(a, side)) * half;
    let (x, y) = ((a - b) * half, (a + b) * half);
    laid(x, y, cross(x, y), POINT, 0.6)
}

pub fn draw_knives(host: &dyn ClientHost, out: &mut dyn WorldDrawContext, all: &[(V3, V3)]) {
    if all.is_empty() {
        return;
    }
    let Some(model) = EYES.lock().ok().and_then(|e| e.models.get(KNIFE_MODEL).copied()) else { return };
    let all: Vec<ModelInstance> = all
        .iter()
        .map(|(at, way)| ModelInstance::new(at.array(), knife(*way), 0xFFFF_FFFF, light(host, *at - *way * 0.3), Overlay::NONE))
        .collect();
    let _ = out.draw_model_instances(model, &all);
}

/// How a ring, a frog or a drill that goes `way` lies, `spin` around.
fn lies(what: Thing, way: V3, spin: f64) -> [f32; 12] {
    let (sin, cos) = spin.sin_cos();
    let up = v3(0.0, 1.0, 0.0);
    match what {
        Thing::Frog => {
            let ahead = v3(way.x, 0.0, way.z);
            let ahead = if ahead.length() > 1e-6 { ahead.normalize() } else { v3(0.0, 0.0, -1.0) };
            laid(cross(up, -ahead), up, -ahead, v3(0.5, 0.0, 0.6875), 6.0)
        }
        Thing::Drill => {
            let y = if way.length() > 1e-6 { way.normalize() } else { v3(0.0, -1.0, 0.0) };
            let x = cross(if y.y.abs() < 0.95 { up } else { v3(1.0, 0.0, 0.0) }, y).normalize();
            let z = cross(x, y);
            laid(x * cos + z * sin, y, z * cos - x * sin, v3(0.5, 0.5, 0.5), 1.0)
        }
        // Tumbling as it flies.
        Thing::Alloy => laid(v3(cos, sin, 0.0), v3(-sin, cos, 0.0), v3(0.0, 0.0, 1.0), v3(0.5, 0.5, 0.5), 0.9),
        _ => laid(v3(cos, 0.0, sin), v3(-sin, 0.0, cos), v3(0.0, -1.0, 0.0), v3(0.5, 0.5, 0.5), 1.2),
    }
}

/// How a turret's head and its gun lie, aiming along `way`: the guns' muzzles are north in the models.
fn aimed(level: usize, way: V3) -> [[f32; 12]; 2] {
    let up = v3(0.0, 1.0, 0.0);
    let flat = v3(way.x, 0.0, way.z);
    let back = if flat.length() > 1e-4 { -flat.normalize() } else { v3(0.0, 0.0, 1.0) };
    let side = cross(up, back);
    let z = if way.length() > 1e-6 { -way.normalize() } else { back };
    [
        laid(side, up, back, v3(0.5, -TURRET_FOOT / 16.0, 0.5), TURRET_SCALE),
        laid(side, cross(z, side), z, v3(0.5, GUNS[level] / 16.0, 0.5), TURRET_SCALE),
    ]
}

/// The ribbon's middle line from the hand to its end, and which way it is wide.
fn ribbon(from: V3, to: V3, bow: V3) -> Vec<(V3, V3)> {
    const PARTS: u32 = 20;
    let along = to - from;
    let wide = {
        let up = v3(0.0, 1.0, 0.0);
        let side = cross(along, up);
        if side.length() > 1e-6 { cross(side.normalize(), along.normalize()) } else { v3(1.0, 0.0, 0.0) }
    };
    (0..=PARTS)
        .map(|i| {
            let t = f64::from(i) / f64::from(PARTS);
            let ripple = wide * ((t * 11.0).sin() * 0.12 * t * (1.0 - t) * 4.0);
            (from + along * t + bow * (4.0 * t * (1.0 - t)) + ripple, wide * (0.05 + 0.07 * t))
        })
        .collect()
}

/// Half a block's cube about its middle, turned by `a`.
fn spun(a: f32) -> [f32; 12] {
    let (s, c) = (a.sin() * CUBE, a.cos() * CUBE);
    [c, 0.0, s, -(c + s) * 0.5, 0.0, CUBE, 0.0, -CUBE * 0.5, -s, 0.0, c, (s - c) * 0.5]
}

const CUBE: f32 = 0.5;

fn light(host: &dyn ClientHost, at: V3) -> LightCoords {
    let pos = [at.x.floor() as i32, at.y.floor() as i32, at.z.floor() as i32];
    let level = host.local_player().and_then(|p| p.entity().level(host));
    let one = |layer| level.and_then(|l| l.brightness(host, layer, pos)).unwrap_or(15).clamp(0, 15) as u8;
    let mut c = LightCoords::FULL_BRIGHT;
    c.block = one(LightLayer::Block);
    c.sky = one(LightLayer::Sky);
    c
}

/// The tree's logs and leaves, as block offsets from its foot.
pub fn tree() -> (Vec<[i32; 3]>, Vec<[i32; 3]>) {
    let mut logs: Vec<[i32; 3]> = (0..8).map(|y| [0, y, 0]).collect();
    // Four boughs, each up and out.
    for (x, z) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
        logs.extend([[x, 5, z], [2 * x, 6, 2 * z], [3 * x, 7, 3 * z]]);
    }
    let mut leaves = Vec::new();
    for x in -5i32..=5 {
        for y in 5i32..=11 {
            for z in -5i32..=5 {
                let r = ((x * x + z * z) as f64 / 27.0 + ((y - 7) * (y - 7)) as f64 / if y < 7 { 5.0 } else { 14.0 }).sqrt();
                // Only the outside: what is inside is never seen.
                if (0.72..=1.0).contains(&r) && !logs.contains(&[x, y, z]) {
                    leaves.push([x, y, z]);
                }
            }
        }
    }
    (logs, leaves)
}

static TREE: LazyLock<(Vec<[i32; 3]>, Vec<[i32; 3]>)> = LazyLock::new(tree);

/// Whose orbs circle, and what they have gathered.
pub fn orbs() -> Vec<(u32, u8)> {
    EYES.lock().map(|e| e.things.iter().filter(|t| t.0 == Thing::Orbs).map(|t| (t.1.owner, t.1.way.x.clamp(0.0, 255.0) as u8)).collect()).unwrap_or_default()
}

/// Where each phantom half is now, and the way it flies.
pub fn ghosts(partial: f32) -> Vec<(V3, V3)> {
    EYES.lock().map(|e| e.ghosts.iter().map(|g| (g.was.lerp(g.at, f64::from(partial)), g.way)).collect()).unwrap_or_default()
}

pub fn draw(host: &dyn ClientHost, out: &mut dyn WorldDrawContext, partial: f32) {
    let Ok(e) = EYES.lock() else { return };
    let part = f64::from(partial);
    for a in &e.anchors {
        let at = a.was.lerp(a.at, part);
        if let Some(model) = e.models.get(ANCHOR_MODEL) {
            let one = ModelInstance::new(at.array(), turn(a.way), 0xFFFF_FFFF, light(host, at), Overlay::NONE);
            let _ = out.draw_model_instances(*model, &[one]);
        }
        let Some((was, now)) = a.hand else { continue };
        let (from, to) = (was.lerp(now, part), at - a.way * ((RING - PIVOT.y) * SCALE));
        let sag = (24.0 - (to - from).length()).clamp(0.0, 12.0) * 0.06;
        let point = |i: u32| {
            let t = f64::from(i) / 32.0;
            from + (to - from) * t - v3(0.0, 4.0 * sag * t * (1.0 - t), 0.0)
        };
        let links: Vec<WorldLine> = (0..32)
            .map(|i| WorldLine::new(point(i).array(), point(i + 1).array(), if i % 2 == 0 { 0xFF6E_7480 } else { 0xFF3A_3E47 }, 4.0, WorldDepth::Tested))
            .collect();
        let _ = out.lines(&links);
    }
    for c in &e.cells {
        let at = c.was.lerp(c.at, part);
        if let Some(model) = e.models.get(CELL_MODEL) {
            let one = ModelInstance::new(at.array(), spun(e.turned + 0.06 * partial), 0xFFFF_FFFF, LightCoords::FULL_BRIGHT, Overlay::NONE);
            let _ = out.draw_model_instances(*model, &[one]);
        }
        if c.way.length() > 1e-3 {
            // A wide orange beam with a bright heart, on what it strikes even as the cell moves.
            let to = (c.at + c.way).array();
            let _ = out.lines(&[
                WorldLine::new(at.array(), to, 0xFFFF_8C1A, 9.0, WorldDepth::Tested),
                WorldLine::new(at.array(), to, 0xFFFF_F0C0, 3.0, WorldDepth::Tested),
            ]);
        }
    }
    for (what, t, was) in &e.things {
        let (at, way) = (t.was.lerp(t.at, part), was.lerp(t.way, part));
        if let Some(level) = what.level() {
            let foot = v3(0.5, -TURRET_FOOT / 16.0, 0.5);
            let still = laid(v3(1.0, 0.0, 0.0), v3(0.0, 1.0, 0.0), v3(0.0, 0.0, 1.0), foot, TURRET_SCALE);
            let gun = at + v3(0.0, muzzle(level), 0.0);
            // While it fires the way is long and between beams short: only its bearing goes over.
            let way = was.normalize().lerp(t.way.normalize(), part);
            let [head, tip] = aimed(level, way);
            let shade = light(host, at + v3(0.0, 0.8, 0.0));
            for (id, (at, lies)) in TURRETS[level].iter().zip([(at, still), (at, head), (gun, tip)]) {
                if let Some(model) = e.models.get(id) {
                    let _ = out.draw_model_instances(*model, &[ModelInstance::new(at.array(), lies, 0xFFFF_FFFF, shade, Overlay::NONE)]);
                }
            }
            if t.way.length() > 1.0 {
                let (from, to) = ((gun + t.way.normalize() * 0.6).array(), (gun + t.way).array());
                let _ = out.lines(&[
                    WorldLine::new(from, to, 0xFF35_D67A, 7.0, WorldDepth::Tested),
                    WorldLine::new(from, to, 0xFFDC_FFEA, 2.5, WorldDepth::Tested),
                ]);
            }
            continue;
        }
        let id = match what {
            Thing::Ring => RING_MODEL,
            Thing::Frog => FROG_MODEL,
            Thing::Drill => DRILL_MODEL,
            Thing::Alloy => ALLOY_MODEL,
            Thing::Orbs | Thing::Turret1 | Thing::Turret2 | Thing::Turret3 | Thing::Turret4 => continue,
            Thing::Whip => {
                let Some((was, now)) = t.hand else { continue };
                let line = ribbon(was.lerp(now, part), at, way);
                let quads: Vec<WorldQuad> = line
                    .windows(2)
                    .enumerate()
                    .map(|(i, w)| {
                        let ((a, wa), (b, wb)) = (w[0], w[1]);
                        let tint = if i % 2 == 0 { 0xFFD8_2A30 } else { 0xFFC0_1E26 };
                        WorldQuad::new([(a + wa).array(), (a - wa).array(), (b - wb).array(), (b + wb).array()], tint, WorldDepth::Tested)
                    })
                    .collect();
                let _ = out.quads(&quads);
                continue;
            }
        };
        if let Some(model) = e.models.get(id) {
            let spin = f64::from(e.turned + 0.06 * partial) * 12.0;
            let shade = light(host, at + v3(0.0, 0.3, 0.0));
            let one = ModelInstance::new(at.array(), lies(*what, way, spin), 0xFFFF_FFFF, shade, Overlay::NONE);
            let _ = out.draw_model_instances(*model, &[one]);
        }
    }
    for at in &e.trees {
        let shade = light(host, *at + v3(0.0, 12.0, 0.0));
        for (id, blocks) in [(LOG_MODEL, &TREE.0), (LEAF_MODEL, &TREE.1)] {
            let Some(model) = e.models.get(id) else { continue };
            let all: Vec<ModelInstance> = blocks
                .iter()
                .map(|b| {
                    let mut one = ModelInstance::at((*at + v3(f64::from(b[0]), f64::from(b[1]), f64::from(b[2]))).array(), 0xFFFF_FFFF);
                    one.light = shade;
                    one
                })
                .collect();
            let _ = out.draw_model_instances(*model, &all);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_told_is_what_is_drawn() {
        let all = [
            Drawn::Anchor { owner: 7, at: v3(1.5, -60.25, 3e6), way: v3(0.0, -1.0, 0.5) },
            Drawn::Tree { owner: 9, at: v3(-4.0, 70.0, 12.0) },
            Drawn::Cell { owner: 30, at: v3(8.0, 71.5, 12.0), beam: v3(-2.0, 0.5, 0.0) },
            Drawn::Ghost { owner: 4, at: v3(8.0, 71.5, -12.0), way: v3(0.5, 0.0, 0.25) },
            Drawn::Thing { what: Thing::Ring, owner: 4, at: v3(8.0, 71.5, -12.0), way: v3(0.5, 0.0, 0.25) },
            Drawn::Thing { what: Thing::Whip, owner: 5, at: v3(8.0, 71.5, -12.0), way: v3(0.5, 0.0, 0.25) },
        ];
        assert_eq!(decode(&encode(&all)).unwrap(), all);
        assert_eq!(decode(&[]).unwrap(), []);
        assert!(decode(&[1, 2, 3]).is_none());
        assert!(decode(&[99; RECORD]).is_none());
    }

    #[test]
    fn the_ring_trails_the_throw() {
        for way in [v3(1.0, 0.0, 0.0), v3(0.0, -1.0, 0.0), v3(0.3, 0.8, -0.5).normalize()] {
            let t = turn(way).map(f64::from);
            let put = |p: V3| v3(t[0] * p.x + t[1] * p.y + t[2] * p.z + t[3], t[4] * p.x + t[5] * p.y + t[6] * p.z + t[7], t[8] * p.x + t[9] * p.y + t[10] * p.z + t[11]);
            assert!(put(PIVOT).length() < 1e-5);
            let ring = put(v3(PIVOT.x, RING, PIVOT.z));
            assert!((ring + way * ((RING - PIVOT.y) * SCALE)).length() < 1e-5, "{ring:?}");
        }
    }

    #[test]
    fn things_lie_as_they_go() {
        let to = |t: [f32; 12], p: V3| {
            let t = t.map(f64::from);
            v3(t[0] * p.x + t[1] * p.y + t[2] * p.z + t[3], t[4] * p.x + t[5] * p.y + t[6] * p.z + t[7], t[8] * p.x + t[9] * p.y + t[10] * p.z + t[11])
        };
        let way = v3(0.6, 0.0, -0.8);
        for i in 0..THINGS.len() {
            assert_eq!(THINGS[i] as usize, i, "sent by its place");
        }
        for level in 0..4 {
            for t in aimed(level, way) {
                let o = to(t, V3::ZERO);
                let (x, y, z) = (to(t, v3(1.0, 0.0, 0.0)) - o, to(t, v3(0.0, 1.0, 0.0)) - o, to(t, v3(0.0, 0.0, 1.0)) - o);
                assert!((cross(x, y).normalize() - z.normalize()).length() < 1e-5, "a turret is not mirrored");
            }
            let down = v3(3.0, -2.0, 1.0);
            let tip = to(aimed(level, down)[1], v3(0.5, GUNS[level] / 16.0, 0.0));
            assert!((tip.normalize() - down.normalize()).length() < 1e-5, "its gun points where it aims");
            assert!(to(aimed(level, down)[1], v3(0.5, 2.0, 0.5)).y > 0.0, "the right way up");
        }
        for what in [Thing::Ring, Thing::Frog, Thing::Drill, Thing::Alloy] {
            let t = lies(what, way, 0.7);
            let o = to(t, V3::ZERO);
            let (x, y, z) = (to(t, v3(1.0, 0.0, 0.0)) - o, to(t, v3(0.0, 1.0, 0.0)) - o, to(t, v3(0.0, 0.0, 1.0)) - o);
            assert!((cross(x, y).normalize() - z.normalize()).length() < 1e-5, "{what:?} is not mirrored");
        }
        let nose = to(lies(Thing::Frog, way, 0.7), v3(0.5, 0.0, 0.1875));
        assert!((nose.normalize() - way).length() < 1e-5, "it looks ahead: {nose:?}");
        let point = to(lies(Thing::Drill, way, 0.7), v3(0.5, 1.0, 0.5));
        assert!((point.normalize() - way).length() < 1e-5);
        let line = ribbon(V3::ZERO, v3(5.0, 0.0, 0.0), v3(0.0, 0.0, 1.0));
        assert!(line[0].0.length() < 1e-9 && (line[20].0 - v3(5.0, 0.0, 0.0)).length() < 1e-9 && line[10].0.z > 0.9);
    }

    #[test]
    fn a_knife_flies_point_first() {
        for way in [v3(1.0, 0.0, 0.0), v3(0.0, -1.0, 0.0), v3(0.3, 0.8, -0.5).normalize()] {
            let t = knife(way).map(f64::from);
            let put = |p: V3| v3(t[0] * p.x + t[1] * p.y + t[2] * p.z + t[3], t[4] * p.x + t[5] * p.y + t[6] * p.z + t[7], t[8] * p.x + t[9] * p.y + t[10] * p.z + t[11]);
            assert!(put(POINT).length() < 1e-5);
            let tail = put(v3(0.1, 0.1, 0.5));
            assert!((tail.normalize() + way).length() < 1e-5 && tail.length() < 0.7, "{tail:?}");
        }
    }

    #[test]
    fn a_cell_turns_about_its_middle() {
        let t = spun(0.7);
        for row in t.chunks_exact(4) {
            assert!((row[0] * 0.5 + row[1] * 0.5 + row[2] * 0.5 + row[3]).abs() < 1e-6);
        }
    }

    #[test]
    fn the_tree_is_a_small_cloud_on_a_trunk() {
        let (logs, leaves) = tree();
        assert!(leaves.len() < 400, "{}", leaves.len());
        assert!(leaves.len() > 100);
        assert!(leaves.iter().all(|l| !logs.contains(l) && l[1] >= 5));
    }
}
