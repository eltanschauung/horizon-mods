//! Wriggle's bugs on the client: the server says who has which (`wriggle`), and each client flies
//! them round her itself, so a swarm costs one short message when it changes and no entity.
//! Bees, butterflies and moths are Forestry's, caterpillars and grubs the game's endermite recoloured, fireflies, cicadas and fire beetles
//! Twilight Forest's, and flies and mosquitoes Alex's Mobs'. Dragonflies are its blue mosquito with a second pair of wings and no legs
//! (a robber fly is one recoloured); [`crate::bug_models`] has the rest of its insects.

use std::collections::HashMap;
use std::sync::{LazyLock, Mutex};

use mod_api::{ClientHost, LightLayer, PipelineQuad, WorldDrawContext};

use crate::rt::cross;
use crate::vec::{V3, v3};

pub const PAYLOAD: &str = "thkaguyamod_native:swarm";

pub const FIREFLY: u8 = 0;
pub const BEE: u8 = 1;
/// A green endermite.
pub const CATERPILLAR: u8 = 2;
/// A yellow one.
pub const GRUB: u8 = 3;
pub const MONARCH: u8 = 4;
pub const BLUE_MORPHO: u8 = 5;
pub const CABBAGE_WHITE: u8 = 6;
pub const EMERALD_PEACOCK: u8 = 7;
// 8 and 9 are the shot colours that pick at random.
pub const POSTMAN: u8 = 10;
pub const CITRUS_SWALLOW: u8 = 11;
pub const SPECKLED_WOOD: u8 = 12;
pub const GOZORA_AZURE: u8 = 13;
pub const ATLAS_MOTH: u8 = 14;
pub const BRIMSTONE_MOTH: u8 = 15;
// From 16 on, a shot of one is the next form.
pub const CICADA: u8 = 16;
pub const FIRE_BEETLE: u8 = 17;
pub const TROPICAL_BEE: u8 = 18;
pub const ICY_BEE: u8 = 19;
pub const SINISTER_BEE: u8 = 20;
pub const END_BEE: u8 = 21;
/// The fire beetle, in blue.
pub const ICE_BEETLE: u8 = 22;
pub const FLY: u8 = 23;
// 24 and 25 would be the colours that pick at random.
pub const MOSQUITO: u8 = 26;
pub const DRAGONFLY: u8 = 27;
pub const TARANTULA_HAWK: u8 = 24;
pub const NETHER_HAWK: u8 = 25;
// Sent as shots, so not 24 or 25.
pub const GLASSWING: u8 = 28;
pub const ZEBRA_SWALLOW: u8 = 29;
pub const BATESIA: u8 = 30;
// From 32 on, none is a shot.
pub const CAVE_CENTIPEDE: u8 = 32;
pub const GAMMAROACH: u8 = 33;
pub const LATTICED_HEATH: u8 = 34;
pub const COCKROACH: u8 = 35;
pub const LEAFCUTTER_ANT: u8 = 36;
pub const ANT_QUEEN: u8 = 37;
pub const GOLDEN_COCKROACH: u8 = 38;
pub const ROBBER_FLY: u8 = 39;
/// The fire beetle, in dark green.
pub const GROUND_BEETLE: u8 = 40;
/// The mosquito, with its belly full.
pub const BLOOD_MOSQUITO: u8 = 41;
/// Every sort there is.
#[cfg(test)]
pub const ALL: [u8; 39] = [0, 1, 2, 3, 4, 5, 6, 7, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 22, 23, 24, 25, 26, 27, 28, 29, 30, 32, 33, 34, 35, 36, 37, 38, 39, 40, 41];

pub const SPRITES: [&str; 39] = [
    "thkaguyamod:entity/bug/firefly",
    "thkaguyamod:entity/bug/honey_bee",
    "thkaguyamod:entity/bug/caterpillar",
    "thkaguyamod:entity/bug/grub",
    "thkaguyamod:entity/bug/monarch",
    "thkaguyamod:entity/bug/blue_morpho",
    "thkaguyamod:entity/bug/cabbage_white",
    "thkaguyamod:entity/bug/emerald_peacock",
    "thkaguyamod:entity/bug/postman",
    "thkaguyamod:entity/bug/citrus_swallow",
    "thkaguyamod:entity/bug/speckled_wood",
    "thkaguyamod:entity/bug/gozora_azure",
    "thkaguyamod:entity/bug/atlas_moth",
    "thkaguyamod:entity/bug/brimstone_moth",
    "thkaguyamod:entity/bug/cicada",
    "thkaguyamod:entity/bug/fire_beetle",
    "thkaguyamod:entity/bug/tropical_bee",
    "thkaguyamod:entity/bug/icy_bee",
    "thkaguyamod:entity/bug/sinister_bee",
    "thkaguyamod:entity/bug/end_bee",
    "thkaguyamod:entity/bug/icy_beetle",
    "thkaguyamod:entity/bug/fly",
    "thkaguyamod:entity/bug/mosquito",
    "thkaguyamod:entity/bug/dragonfly",
    "thkaguyamod:entity/bug/glasswing",
    "thkaguyamod:entity/bug/zebra_swallow",
    "thkaguyamod:entity/bug/batesia",
    "thkaguyamod:entity/bug/tarantula_hawk",
    "thkaguyamod:entity/bug/nether_hawk",
    "thkaguyamod:entity/bug/cave_centipede",
    "thkaguyamod:entity/bug/gammaroach",
    "thkaguyamod:entity/bug/latticed_heath",
    "thkaguyamod:entity/bug/cockroach",
    "thkaguyamod:entity/bug/leafcutter_ant",
    "thkaguyamod:entity/bug/ant_queen",
    "thkaguyamod:entity/bug/golden_cockroach",
    "thkaguyamod:entity/bug/robber_fly",
    "thkaguyamod:entity/bug/ground_beetle",
    "thkaguyamod:entity/bug/blood_mosquito",
];

fn sprite(kind: u8) -> &'static str {
    SPRITES[match kind {
        0..=7 => usize::from(kind),
        10..=23 => usize::from(kind) - 2,
        26..=27 => usize::from(kind) - 4,
        28..=30 => usize::from(kind) - 4,
        24..=25 => usize::from(kind) + 3,
        32..=41 => usize::from(kind) - 3,
        _ => 0,
    }]
}

/// One person's bugs, and those off stinging someone (by place in `kinds`) now.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Swarm {
    pub owner: u32,
    pub kinds: Vec<u8>,
    pub dives: Vec<(u8, u32)>,
}

pub fn encode(all: &[Swarm]) -> Vec<u8> {
    let mut out = Vec::new();
    for s in all {
        out.extend(s.owner.to_le_bytes());
        out.push(s.kinds.len() as u8);
        out.extend(&s.kinds);
        out.push(s.dives.len() as u8);
        for (slot, target) in &s.dives {
            out.push(*slot);
            out.extend(target.to_le_bytes());
        }
    }
    out
}

pub fn decode(mut b: &[u8]) -> Option<Vec<Swarm>> {
    let mut out = Vec::new();
    while !b.is_empty() {
        let word = |b: &[u8]| Some(u32::from_le_bytes(b.get(..4)?.try_into().ok()?));
        let owner = word(b)?;
        let n = usize::from(*b.get(4)?);
        let kinds = b.get(5..5 + n)?.to_vec();
        b = &b[5 + n..];
        let m = usize::from(*b.first()?);
        b = &b[1..];
        let mut dives = Vec::new();
        for _ in 0..m {
            dives.push((*b.first()?, word(b.get(1..)?)?));
            b = &b[5..];
        }
        out.push(Swarm { owner, kinds, dives });
        if out.len() > 256 {
            return None;
        }
    }
    Some(out)
}

struct Seen {
    swarm: Swarm,
    was: V3,
    at: V3,
    /// Each bug off stinging: whom, for how many ticks so far, and where they were last.
    out: HashMap<u8, (u32, u32, V3)>,
}

#[derive(Default)]
struct Eyes {
    news: Option<Vec<Swarm>>,
    seen: Vec<Seen>,
    time: u64,
}

static EYES: LazyLock<Mutex<Eyes>> = LazyLock::new(Default::default);
/// Ticks out to whom it stings, and as many back.
const DIVE: u32 = 8;

pub fn receive(bytes: &[u8]) {
    if let (Some(s), Ok(mut e)) = (decode(bytes), EYES.lock()) {
        e.news = Some(s);
    }
}

pub fn clear() {
    if let Ok(mut e) = EYES.lock() {
        e.news = None;
        e.seen.clear();
    }
}

pub fn client_tick(host: &dyn ClientHost) {
    let Ok(mut e) = EYES.lock() else { return };
    e.time += 1;
    let place = |id: u32| host.entity(id).and_then(|x| x.position(host)).map(V3::from_array);
    if let Some(news) = e.news.take() {
        let mut old = std::mem::take(&mut e.seen);
        for swarm in news {
            let before = old.iter().position(|s| s.swarm.owner == swarm.owner).map(|i| old.swap_remove(i));
            let mut s = before.unwrap_or_else(|| Seen { swarm: Swarm::default(), was: V3::ZERO, at: V3::ZERO, out: HashMap::new() });
            for (slot, target) in &swarm.dives {
                if !s.swarm.dives.contains(&(*slot, *target)) {
                    s.out.insert(*slot, (*target, 0, s.at));
                }
            }
            s.swarm = swarm;
            e.seen.push(s);
        }
    }
    for s in &mut e.seen {
        let now = place(s.swarm.owner);
        let to = now.unwrap_or(s.at);
        // Far off at once: she was elsewhere, or not here yet.
        s.was = if (to - s.at).length() > 8.0 { to } else { s.at };
        s.at = to;
        s.out.retain(|_, (target, n, at)| {
            *n += 1;
            if let Some(t) = place(*target) {
                *at = t + v3(0.0, 0.9, 0.0);
            }
            *n < 2 * DIVE
        });
    }
}

/// Quads by the texture they wear.
pub type Batch = HashMap<&'static str, Vec<PipelineQuad>>;

fn quad(out: &mut Batch, tex: &'static str, corners: [V3; 4], uv: [f32; 4], size: [f32; 2], argb: u32) {
    let [u0, v0, u1, v1] = uv;
    let (u0, u1, v0, v1) = (u0 / size[0], u1 / size[0], v0 / size[1], v1 / size[1]);
    out.entry(tex).or_default().push(PipelineQuad::new(corners.map(V3::array), [[u0, v0], [u0, v1], [u1, v1], [u1, v0]], argb));
}

/// The way it goes, its right and its up.
fn frame(way: V3) -> (V3, V3, V3) {
    let f = if way.length() > 1e-6 { way.normalize() } else { v3(0.0, 0.0, 1.0) };
    let r = cross(f, v3(0.0, 1.0, 0.0));
    let r = if r.length() > 1e-4 { r.normalize() } else { v3(1.0, 0.0, 0.0) };
    (f, r, cross(r, f))
}

/// A box of the game's own sort, `size` wide, high and long, its texture at `at` of a sheet `sheet`
/// big: `nose` is the middle of its front, `k` a pixel.
#[allow(clippy::too_many_arguments)]
pub fn cube(out: &mut Batch, tex: &'static str, nose: V3, axes: (V3, V3, V3), size: [f32; 3], at: [f32; 2], sheet: [f32; 2], k: f64, argb: u32) {
    let (f, r, u) = axes;
    let [w, h, d] = size;
    let [x, y] = at;
    let p = |a: f64, b: f64, c: f64| nose + r * (f64::from(w) * 0.5 * a * k) + u * (f64::from(h) * 0.5 * b * k) - f * (f64::from(d) * c * k);
    let mut face = |c: [V3; 4], uv: [f32; 4]| quad(out, tex, c, uv, sheet, argb);
    // Each from its top left, down, across.
    face([p(-1.0, 1.0, 1.0), p(-1.0, 1.0, 0.0), p(1.0, 1.0, 0.0), p(1.0, 1.0, 1.0)], [x + d, y, x + d + w, y + d]);
    face([p(-1.0, -1.0, 1.0), p(-1.0, -1.0, 0.0), p(1.0, -1.0, 0.0), p(1.0, -1.0, 1.0)], [x + d + w, y, x + d + 2.0 * w, y + d]);
    face([p(-1.0, 1.0, 1.0), p(-1.0, -1.0, 1.0), p(-1.0, -1.0, 0.0), p(-1.0, 1.0, 0.0)], [x, y + d, x + d, y + d + h]);
    face([p(-1.0, 1.0, 0.0), p(-1.0, -1.0, 0.0), p(1.0, -1.0, 0.0), p(1.0, 1.0, 0.0)], [x + d, y + d, x + d + w, y + d + h]);
    face([p(1.0, 1.0, 0.0), p(1.0, -1.0, 0.0), p(1.0, -1.0, 1.0), p(1.0, 1.0, 1.0)], [x + d + w, y + d, x + 2.0 * d + w, y + d + h]);
    face([p(1.0, 1.0, 1.0), p(1.0, -1.0, 1.0), p(-1.0, -1.0, 1.0), p(-1.0, 1.0, 1.0)], [x + 2.0 * d + w, y + d, x + 2.0 * d + 2.0 * w, y + d + h]);
}

/// One wing: `hinge` on its body, `out_way` out along it.
#[allow(clippy::too_many_arguments)]
fn wing(out: &mut Batch, tex: &'static str, hinge: V3, along: V3, out_way: V3, long: f64, uv: [f32; 4], sheet: [f32; 2], argb: u32) {
    // `uv`: from its hinge at the front to its tip at the back.
    let front = hinge + along * (long * 0.5);
    let back = hinge - along * (long * 0.5);
    quad(out, tex, [front, back, back + out_way, front + out_way], uv, sheet, argb);
}

/// An endermite's body: each piece's size and place on its sheet, from the head.
const ENDERMITE_PIECES: [([f32; 3], [f32; 2]); 4] = [
    ([4.0, 3.0, 2.0], [0.0, 0.0]),
    ([6.0, 4.0, 5.0], [0.0, 5.0]),
    ([3.0, 3.0, 1.0], [0.0, 14.0]),
    ([1.0, 2.0, 1.0], [0.0, 18.0]),
];

/// Forestry's bee: each piece's size, place on its sheet and corner.
const BEE_PIECES: [([f32; 3], [f32; 2], [f64; 3]); 8] = [
    ([1.0, 2.0, 1.0], [18.0, 11.0], [0.0, 1.0, -2.0]),
    ([3.0, 3.0, 1.0], [28.0, 14.0], [-1.0, 0.0, -1.0]),
    ([3.0, 3.0, 3.0], [10.0, 14.0], [-1.0, 0.0, 1.0]),
    ([2.0, 2.0, 1.0], [4.0, 14.0], [-0.5, 0.533, 4.0]),
    ([1.0, 1.0, 1.0], [0.0, 14.0], [0.0, 1.0, 5.0]),
    ([2.0, 2.0, 1.0], [22.0, 14.0], [-0.5, 0.5, 0.0]),
    ([1.0, 1.0, 1.0], [22.0, 9.0], [-1.0, 0.0, -2.0]),
    ([1.0, 1.0, 1.0], [18.0, 9.0], [1.0, 0.0, -2.0]),
];

fn crawls(kind: u8) -> bool {
    matches!(kind, CATERPILLAR | GRUB | FIRE_BEETLE | ICE_BEETLE | GROUND_BEETLE | CAVE_CENTIPEDE | GAMMAROACH | COCKROACH | LEAFCUTTER_ANT | ANT_QUEEN | GOLDEN_COCKROACH)
}

/// The faces of those that have a model of their own.
fn model(kind: u8) -> Option<&'static [crate::bug_models::Face]> {
    use crate::bug_models as m;
    Some(match kind {
        TARANTULA_HAWK | NETHER_HAWK => &m::TARANTULA_HAWK,
        CAVE_CENTIPEDE => &m::CAVE_CENTIPEDE,
        GAMMAROACH => &m::GAMMAROACH,
        COCKROACH | GOLDEN_COCKROACH => &m::COCKROACH,
        LEAFCUTTER_ANT => &m::LEAFCUTTER_ANT,
        ANT_QUEEN => &m::ANT_QUEEN,
        _ => return None,
    })
}
/// Where the wings of a hawk are hinged: out from its middle, and up.
const HAWK_HINGE: [f64; 2] = [0.0114, 0.0878];

/// Draws a bug of `kind` at `at` going `way`; `time` in ticks moves its wings, `shade` is the light on it.
#[allow(clippy::too_many_arguments)]
pub fn one(out: &mut Batch, kind: u8, at: V3, way: V3, time: f64, shade: f32, right: V3, up: V3) {
    let l = (shade.clamp(0.0, 1.0) * 255.0) as u32;
    let argb = 0xFF00_0000 | l << 16 | l << 8 | l;
    let tex = sprite(kind);
    let axes = frame(way);
    let (f, r, u) = axes;
    if let Some(faces) = model(kind) {
        let left = -r;
        let (s, c) = (0.7 * (time * 1.9).sin()).sin_cos();
        // Those that walk sway a little as they go.
        let sway = if crawls(kind) { 0.05 * (time * 0.8).sin() } else { 0.0 };
        for crate::bug_models::Face(corners, uv, wing) in faces {
            let at = |i: usize| {
                let [mut x, mut y, z] = [0, 1, 2].map(|k| f64::from(corners[3 * i + k]));
                if *wing != 0 {
                    let side = f64::from(*wing);
                    let (out_way, high) = (x * side - HAWK_HINGE[0], y - HAWK_HINGE[1]);
                    (x, y) = ((HAWK_HINGE[0] + out_way * c - high * s) * side, HAWK_HINGE[1] + out_way * s + high * c);
                }
                at + left * (x + sway * z) + u * y + f * z
            };
            quad(out, tex, [at(0), at(1), at(2), at(3)], *uv, [1.0, 1.0], argb);
        }
        return;
    }
    match kind {
        FIREFLY | CICADA => {
            let k = 0.022;
            let sheet = [64.0, 32.0];
            let firefly = kind == FIREFLY;
            let argb = if firefly { 0xFFFF_FFFF } else { argb };
            // Their heads are at the back of their boxes.
            let turned = (-f, -r, u);
            let tail = |z: f64, y: f64| at - f * (z * k) + u * (y * k);
            cube(out, tex, tail(4.0, 0.0), turned, [4.0, 2.0, 6.0], [0.0, 11.0], sheet, k, argb);
            cube(out, tex, tail(5.0, -0.5), turned, [2.0, 1.0, 8.0], [0.0, 0.0], sheet, k, argb);
            let long = if firefly { 10.0 } else { 9.0 };
            let legs = tail(5.0 - long * 0.5, -0.9);
            let (side, front) = (r * (4.0 * k), f * (long * 0.5 * k));
            let l = long as f32;
            quad(out, tex, [legs + front - side, legs - front - side, legs - front + side, legs + front + side], [l, 21.0, l + 8.0, 21.0 + l], sheet, argb);
            if firefly {
                // Its light comes and goes.
                let glow = 0.5 + 0.5 * (time * 0.13).sin();
                let half = 0.07 + 0.08 * glow;
                let c = tail(3.0, 0.0);
                let alpha = (90.0 + 165.0 * glow) as u32;
                quad(out, tex, [c - right * half + up * half, c - right * half - up * half, c + right * half - up * half, c + right * half + up * half], [30.0, 0.0, 40.0, 10.0], sheet, alpha << 24 | 0x00FF_FFFF);
            } else {
                for x in [-2.0, 2.0] {
                    cube(out, tex, tail(-2.0, 1.0) + r * (x * k), turned, [2.0; 3], [20.0, 15.0], sheet, k, argb);
                }
                let buzz = 0.4 * (time * 2.3).sin();
                cube(out, tex, tail(7.0, 1.7 + buzz), turned, [8.0, 1.0, 8.0], [20.0, 0.0], sheet, k, argb);
            }
        }
        FIRE_BEETLE | ICE_BEETLE | GROUND_BEETLE => {
            let k = 0.016;
            let sheet = [64.0, 32.0];
            let mid = at + u * (4.0 * k);
            cube(out, tex, mid + f * (11.0 * k) - u * k, axes, [8.0, 6.0, 6.0], [0.0, 0.0], sheet, k, argb);
            cube(out, tex, mid + f * (4.5 * k), axes, [9.0, 8.0, 2.0], [0.0, 22.0], sheet, k, argb);
            // Its rear end is a box stood on its face.
            cube(out, tex, mid - f * (5.0 * k) - u * (4.0 * k), (-u, r, f), [12.0, 14.0, 9.0], [22.0, 9.0], sheet, k, argb);
            for side in [-1.0, 1.0] {
                for (i, z) in [4.0, 1.0, -4.0].into_iter().enumerate() {
                    let step = (time * 0.9 + i as f64 * 2.1 + side).sin() * 0.25;
                    let out_way = (r * side * 0.94 - u * 0.34 + f * (0.3 - 0.3 * i as f64 + step)).normalize();
                    let along = cross(u, out_way * side).normalize();
                    let middle = mid + r * (side * 4.0 * k) - u * (3.0 * k) + f * (z * k) + out_way * (4.0 * k);
                    let right = out_way * side;
                    cube(out, tex, middle + along * k, (along, right, cross(right, along)), [10.0, 2.0, 2.0], [40.0, 0.0], sheet, k, argb);
                }
            }
        }
        BEE | TROPICAL_BEE | ICY_BEE | SINISTER_BEE | END_BEE => {
            let k = 0.03;
            let sheet = [64.0, 32.0];
            // Forestry's model: x to its left, y down, z back, about its middle.
            let left = -r;
            let place = |x: f64, y: f64, z: f64| at + left * ((x - 0.5) * k) - u * ((y - 1.5) * k) - f * ((z - 2.0) * k);
            for (size, uv, [x, y, z]) in BEE_PIECES {
                let nose = place(x + f64::from(size[0]) * 0.5, y + f64::from(size[1]) * 0.5, z);
                cube(out, tex, nose, (f, left, u), size, uv, sheet, k, argb);
            }
            let lift = (time * 1.3).cos() * std::f64::consts::FRAC_PI_4;
            for (side, hinge, uv) in [(1.0, 1.0, [6.0, 6.0, 9.0, 0.0]), (-1.0, 0.0, [9.0, 13.0, 6.0, 7.0])] {
                let level = (left * side + f * 0.14).normalize();
                let along = (f - left * (side * 0.14)).normalize();
                let out_way = (level * lift.cos() + u * lift.sin()) * (3.0 * k);
                wing(out, tex, place(hinge, -0.1, 2.5), along, out_way, 6.0 * k, uv, sheet, argb);
            }
        }
        FLY => {
            let k = 0.028;
            let sheet = [32.0, 32.0];
            let left = -r;
            let place = |x: f64, y: f64, z: f64| at + left * (x * k) - u * (y * k) - f * (z * k);
            cube(out, tex, place(0.0, 0.0, -3.0), (f, left, u), [4.0, 4.0, 6.0], [0.0, 0.0], sheet, k, argb);
            cube(out, tex, place(0.0, 2.5, -2.0), (f, left, u), [3.0, 1.0, 5.0], [0.0, 11.0], sheet, k, argb);
            quad(out, tex, [place(0.0, 0.0, -2.0), place(0.0, 4.0, -2.0), place(0.0, 4.0, -4.0), place(0.0, 0.0, -4.0)], [15.0, 18.0, 17.0, 22.0], sheet, argb);
            let lift = 0.3 + 0.6 * (time * 2.1).sin();
            for side in [-1.0, 1.0] {
                let out_way = (left * (side * lift.cos()) + u * lift.sin()) * (4.0 * k);
                wing(out, tex, place(side, -2.0, -0.5), f, out_way, 3.0 * k, [15.0, 14.0, 19.0, 11.0], sheet, argb);
            }
        }
        MOSQUITO | BLOOD_MOSQUITO | DRAGONFLY | ROBBER_FLY => {
            let dragonfly = matches!(kind, DRAGONFLY | ROBBER_FLY);
            let k = if dragonfly { 0.0125 } else { 0.0085 };
            let sheet = [128.0, 128.0];
            let left = -r;
            // Alex's Mobs' model about the middle of its length: x to its left, y down, z back.
            let place = |x: f64, y: f64, z: f64| at + left * (x * k) - u * (y * k) - f * ((z - 5.0) * k);
            let axes = (f, left, u);
            cube(out, tex, place(0.0, -0.5, -3.75), axes, [6.0, 6.0, 6.0], [31.0, 65.0], sheet, k, argb);
            cube(out, tex, place(0.0, -0.9, 2.25), axes, [4.0, 4.0, 16.0], [48.0, 83.0], sheet, k, argb);
            cube(out, tex, place(0.0, 0.5, -7.75), axes, [4.0, 4.0, 4.0], [56.0, 65.0], sheet, k, argb);
            if kind == BLOOD_MOSQUITO {
                // Full: the belly again, half as big again about its own middle.
                cube(out, tex, place(0.0, -0.4, 0.25), axes, [4.0, 4.0, 16.0], [48.0, 83.0], sheet, k * 1.5, argb);
            }
            let beat = (time * if dragonfly { 1.7 } else { 2.6 }).sin();
            // The hind pair of a dragonfly beats against the other.
            for (z, sweep, lift) in [(-0.75, 0.12, 0.1 + 0.4 * beat), (2.5, -0.22, 0.1 - 0.4 * beat)].into_iter().take(1 + usize::from(dragonfly)) {
                for (side, uv) in [(1.0, [42.0, 64.0, 60.0, 59.0]), (-1.0, [60.0, 58.0, 42.0, 53.0])] {
                    let level = (left * side + f * sweep).normalize();
                    let along = (f - left * (side * sweep)).normalize();
                    let out_way = (level * f64::cos(lift) + u * f64::sin(lift)) * (18.0 * k);
                    wing(out, tex, place(side * 2.7, -3.2, z + 0.75), along, out_way, 5.0 * k, uv, sheet, argb);
                }
            }
            if !dragonfly {
                // What it bites with, down and forward.
                let (down, ahead) = (0.843, 0.537);
                let mouth = place(0.0, 2.5, -7.25);
                let way = -u * ahead + f * down;
                let front = f * ahead + u * down;
                cube(out, tex, mouth + way * (4.0 * k) + front * k, (front, left, -way), [1.0, 8.0, 1.0], [23.0, 0.0], sheet, k, argb);
                let legs = [(0.5236f64, 0.0, [0.0, 51.0], [37.0, 37.0]), (0.0, 0.4, [37.0, 16.0], [0.0, 35.0]), (-0.8727, 0.9, [37.0, 0.0], [0.0, 19.0])];
                for (turn, back, one, other) in legs {
                    for (side, [x, y]) in [(1.0, one), (-1.0, other)] {
                        let hinge = |down: f64| place(side * 3.0, 2.5 + down, -2.75 + back);
                        let off = (left * (side * turn.cos()) + f * turn.sin()) * (18.0 * k);
                        let (near, far) = if side > 0.0 { (x, x + 18.0) } else { (x + 18.0, x) };
                        quad(out, tex, [hinge(-8.0), hinge(7.0), hinge(7.0) + off, hinge(-8.0) + off], [near, y, far, y + 15.0], sheet, argb);
                    }
                }
            }
        }
        CATERPILLAR | GRUB => {
            let k = 0.026;
            let long: f32 = ENDERMITE_PIECES.iter().map(|p| p.0[2]).sum();
            let mut back = 0.0;
            for (i, (size, uv)) in ENDERMITE_PIECES.iter().enumerate() {
                let sway = (time * 0.9 + i as f64 * 0.8).sin() * 0.6 * k;
                let nose = at + f * (f64::from(long * 0.5 - back) * k) + u * (f64::from(size[1]) * 0.5 * k) + r * sway;
                cube(out, tex, nose, axes, *size, *uv, [64.0, 32.0], k, argb);
                back += size[2];
            }
        }
        _ => {
            let k = 0.024;
            let sheet = [64.0, 32.0];
            let lift = 0.35 + 0.85 * (time * 0.75).sin();
            for (side, uv) in [(-1.0, [20.0, 14.0, 13.0, 27.0]), (1.0, [13.0, 0.0, 20.0, 13.0])] {
                let out_way = (r * (side * lift.cos()) + u * lift.sin()) * (7.0 * k);
                wing(out, tex, at + r * (side * 0.5 * k), f, out_way, 13.0 * k, uv, sheet, argb);
            }
            wing(out, tex, at - r * (0.5 * k) + u * (0.3 * k), f, r * k, 7.0 * k, [47.0, 0.0, 48.0, 7.0], sheet, argb);
        }
    }
}

/// Where bug `i` of `n` flies about her feet at `time`, and its way.
fn orbit(i: usize, kind: u8, time: f64) -> (V3, V3) {
    let seed = i as f64;
    let turn = if i % 2 == 0 { 1.0 } else { -1.0 };
    let speed = turn * (0.045 + 0.012 * (seed * 1.7).sin().abs());
    // Not at her eyes: at arm's length and more.
    let radius = 1.15 + 0.55 * (seed * 2.399).sin().abs() + 0.12 * (time * 0.05 + seed).sin();
    let a = time * speed + seed * 2.399_963;
    let high = if crawls(kind) { 0.02 } else { 0.55 + 1.35 * (seed * 0.618_034).fract() + 0.14 * (time * 0.11 + seed * 1.3).sin() };
    (v3(a.cos() * radius, high, a.sin() * radius), v3(-a.sin() * turn, 0.0, a.cos() * turn))
}

pub fn shade(host: &dyn ClientHost, at: V3) -> f32 {
    let pos = [at.x.floor() as i32, at.y.floor() as i32, at.z.floor() as i32];
    let level = host.local_player().and_then(|p| p.entity().level(host));
    let one = |layer| level.and_then(|l| l.brightness(host, layer, pos)).unwrap_or(15).clamp(0, 15) as f32;
    let sky = level.and_then(|l| l.day_time(host)).map_or(1.0, |t| if t.rem_euclid(24000) < 13000 { 1.0 } else { 0.35 });
    0.25 + 0.75 * one(LightLayer::Block).max(one(LightLayer::Sky) * sky) / 15.0
}

/// How big her own bugs are to her in first person, beside what others see.
const SPECK: f64 = 0.35;

/// One bug at `size` of its own.
#[allow(clippy::too_many_arguments)]
fn sized(out: &mut Batch, size: f64, kind: u8, at: V3, way: V3, time: f64, shade: f32, right: V3, up: V3) {
    let mut bug = Batch::new();
    one(&mut bug, kind, at, way, time, shade, right, up);
    for (tex, mut quads) in bug {
        for q in &mut quads {
            q.corners = q.corners.map(|c| (at + (V3::from_array(c) - at) * size).array());
        }
        out.entry(tex).or_default().extend(quads);
    }
}

pub fn draw(host: &dyn ClientHost, out: &mut Batch, partial: f32, right: V3, up: V3) {
    let Ok(e) = EYES.lock() else { return };
    let part = f64::from(partial);
    let time = e.time as f64 + part;
    // Around her own eyes they are only specks.
    let mine = host.local_player().map(|p| p.entity().id()).filter(|_| host.camera_type() == mod_api::CameraType::FirstPerson);
    for s in &e.seen {
        if host.entity(s.swarm.owner).is_none() {
            continue;
        }
        let feet = s.was.lerp(s.at, part);
        let shade = shade(host, feet + v3(0.0, 1.0, 0.0));
        for (i, kind) in s.swarm.kinds.iter().enumerate() {
            let (off, mut way) = orbit(i, *kind, time);
            let mut at = feet + off;
            let mut size = if mine == Some(s.swarm.owner) { SPECK } else { 1.0 };
            if let Some((_, n, to)) = s.out.get(&(i as u8)) {
                let t = (f64::from(*n) + part) / f64::from(DIVE);
                let near = (1.0 - (t - 1.0).abs()).clamp(0.0, 1.0);
                let ahead = *to - at;
                way = if t < 1.0 { ahead } else { -ahead };
                at = at.lerp(*to, near);
                size += (1.0 - size) * near;
            }
            sized(out, size, *kind, at, way, time + i as f64 * 2.7, shade, right, up);
        }
    }
}

pub fn any() -> bool {
    EYES.lock().is_ok_and(|e| !e.seen.is_empty())
}

pub fn flush(host: &dyn ClientHost, draw: &mut dyn WorldDrawContext, batch: Batch) {
    for (tex, quads) in batch {
        if let Ok(pipeline) = host.render_assets().render_pipeline(&crate::pipeline_name(tex)) {
            let _ = draw.pipeline_quads(pipeline, &quads);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_swarm_comes_through_whole() {
        let all = vec![
            Swarm { owner: 7, kinds: vec![FIREFLY, BEE, BRIMSTONE_MOTH], dives: vec![(1, 99), (2, 100_000)] },
            Swarm { owner: 8, kinds: vec![], dives: vec![] },
        ];
        assert_eq!(decode(&encode(&all)), Some(all));
        assert_eq!(decode(&[]), Some(vec![]));
        assert_eq!(decode(&[1, 2, 3]), None);
        assert_eq!(decode(&[1, 0, 0, 0, 9, 1]), None);
    }

    #[test]
    fn every_bug_is_drawn_small_and_where_it_is() {
        for kind in ALL {
            let mut b = Batch::new();
            let at = v3(10.0, 64.0, -5.0);
            one(&mut b, kind, at, v3(1.0, 0.0, 0.2), 13.0, 1.0, v3(1.0, 0.0, 0.0), v3(0.0, 1.0, 0.0));
            assert!(b.contains_key(sprite(kind)), "{kind}");
            for q in b.values().flatten() {
                assert!(q.corners.iter().all(|c| (V3::from_array(*c) - at).length() < 0.4), "{kind}");
                assert!(q.uv.iter().flatten().all(|v| (0.0..=1.0).contains(v)), "{kind} {:?}", q.uv);
            }
        }
        let names: std::collections::HashSet<_> = SPRITES.iter().map(|s| s.rsplit('/').next()).collect();
        assert_eq!(names.len(), SPRITES.len());
    }

    #[test]
    fn hers_are_specks_to_her() {
        for kind in [FIREFLY, BEE, BRIMSTONE_MOTH] {
            let (mut big, mut small) = (Batch::new(), Batch::new());
            let (at, way, right, up) = (v3(10.0, 64.0, -5.0), v3(1.0, 0.0, 0.2), v3(1.0, 0.0, 0.0), v3(0.0, 1.0, 0.0));
            sized(&mut big, 1.0, kind, at, way, 13.0, 1.0, right, up);
            sized(&mut small, SPECK, kind, at, way, 13.0, 1.0, right, up);
            let far = |b: &Batch| b.values().flatten().flat_map(|q| q.corners).map(|c| (V3::from_array(c) - at).length()).fold(0.0, f64::max);
            assert!((far(&small) - far(&big) * SPECK).abs() < 1e-6 && far(&small) > 0.0);
        }
    }

    #[test]
    fn they_keep_off_her_eyes() {
        for i in 0..24 {
            for t in 0..200 {
                let (p, _) = orbit(i, BEE, f64::from(t) * 7.0);
                assert!((1.0..2.0).contains(&p.x.hypot(p.z)) && (0.3..2.2).contains(&p.y));
            }
        }
    }
}
