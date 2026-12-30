//! Nue makes things look like what they are not (Lunatic's Magic page asks for her spell with its
//! tag; `signature` fires it):
//! - A mob her seeds hit goes after things that aren't there: monsters run down and turn on empty
//!   air, villagers run from it, wardens (and any sculk) hear steps somewhere else. Animals think
//!   she has food and come to her; her seeds do them no harm.
//! - A player they hit sees every full block near them as some other block and every item as some
//!   other item under a scrambled name, for five seconds. Only their own screen changes: the server
//!   tells their client ([`PAYLOAD`]), and nothing in the world does.
//!
//! Her trident throws three shots at a time, and is a sword in the hand.

use std::cell::Cell;
use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, LazyLock, Mutex, RwLock};
use std::time::{Duration, Instant};

use mod_api::{
    BlockPart, BlockRenderVisibilityEvent, BlockState, ClientHost, GameEventContext, HookId, Host, HostBlockStates, LightLayer,
    SectionGeometry, SectionGeometryContext, SectionQuad, ServerHost, Text,
};

use crate::items::{color, cooled, sound};
use crate::sdk::{Caster, SpellHost};
use crate::shot::{form, shot_full};
use crate::vec::{V3, angle, v3};

/// To one player's client: their eyes are fooled from now, with this seed (8 bytes).
pub const PAYLOAD: &str = "thkaguyamod_native:fooled";

const MOB_TICKS: u64 = 10 * 20;
const PLAYER_FOR: Duration = Duration::from_secs(5);
/// How far off what isn't there is.
const FAR: (f64, f64) = (7.0, 14.0);
/// Its next place is picked this often, or once the mob gets to it.
const MOVES_EVERY: u64 = 60;

/// What a fooled mob does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fooled {
    /// Hunts what isn't there.
    Hunts,
    /// Runs from it.
    Flees,
    /// Comes to Nue, who seems to have food.
    Follows,
    /// Hears things somewhere else.
    Hears,
}

pub fn fooled(kind: &str) -> Fooled {
    match kind.rsplit(':').next().unwrap_or(kind) {
        "warden" => Fooled::Hears,
        "villager" | "wandering_trader" => Fooled::Flees,
        _ if crate::passive(kind) => Fooled::Follows,
        _ => Fooled::Hunts,
    }
}

struct Mark {
    how: Fooled,
    nue: u32,
    dimension: String,
    until: u64,
    spot: [f64; 3],
    moves: u64,
}

#[derive(Default)]
struct State {
    now: u64,
    seeds: HashSet<u32>,
    marks: HashMap<u32, Mark>,
    /// Players fooled, and until when: hit again meanwhile, it does not start over.
    players: HashMap<u32, u64>,
}

static STATE: LazyLock<Mutex<State>> = LazyLock::new(Default::default);

pub fn seeds(ids: impl IntoIterator<Item = u32>) {
    if let Ok(mut s) = STATE.lock() {
        if s.seeds.len() > 4096 {
            s.seeds.clear();
        }
        s.seeds.extend(ids);
    }
}

/// Whether `shot` is one of her seeds, which reach animals too.
pub fn is_seed(shot: u32) -> bool {
    STATE.lock().is_ok_and(|s| s.seeds.contains(&shot))
}

/// Somewhere `far` blocks from `at`, `turn` of the way round.
fn somewhere(at: [f64; 3], turn: f32, far: f32) -> [f64; 3] {
    let a = f64::from(turn) * std::f64::consts::TAU;
    let r = FAR.0 + (FAR.1 - FAR.0) * f64::from(far);
    [at[0] + a.cos() * r, at[1], at[2] + a.sin() * r]
}

/// Not through the server's own dice: this is called while it moves its shots.
fn dice() -> f32 {
    static SEED: AtomicU64 = AtomicU64::new(0x9E37_79B9_7F4A_7C15);
    let x = SEED.fetch_add(0x9E37_79B9_7F4A_7C15, Ordering::Relaxed);
    (mix(x) >> 40) as f32 / (1u64 << 24) as f32
}

/// `shot`, fired by `nue`, hit `victim`.
pub fn hit(host: &mut dyn ServerHost, shot: u32, nue: u32, victim: u32, kind: &str, dimension: &str) {
    if !is_seed(shot) || kind.starts_with("alice_dolls:") {
        return;
    }
    if kind == "minecraft:player" {
        {
            let Ok(mut s) = STATE.lock() else { return };
            let now = s.now;
            if s.players.get(&victim).is_some_and(|t| now < *t) {
                return;
            }
            s.players.insert(victim, now + PLAYER_FOR.as_secs() * 20);
        }
        let salt = mix(u64::from(shot) << 32 | u64::from(victim)).max(1);
        if let Some(p) = host.players().server_players().into_iter().find(|p| p.entity().id() as u32 == victim) {
            let _ = p.send_payload(host, &mod_api::PayloadId(PAYLOAD.into()), mod_api::PayloadBytes(salt.to_le_bytes().to_vec()));
        }
        return;
    }
    let Some(e) = host.entity(victim) else { return };
    if host.mob(e).is_none() {
        return;
    }
    let Some(at) = e.position(host) else { return };
    let Ok(mut s) = STATE.lock() else { return };
    let mark = Mark {
        how: fooled(kind),
        nue,
        dimension: dimension.to_owned(),
        until: s.now + MOB_TICKS,
        spot: somewhere(at, dice(), dice()),
        moves: 0,
    };
    s.marks.insert(victim, mark);
}

/// Each server tick.
pub fn tick(host: &mut dyn ServerHost) {
    let (now, marks) = {
        let Ok(mut s) = STATE.lock() else { return };
        s.now += 1;
        let now = s.now;
        s.players.retain(|_, t| now < *t);
        if s.marks.is_empty() {
            return;
        }
        (now, std::mem::take(&mut s.marks))
    };
    let mut kept = HashMap::with_capacity(marks.len());
    for (id, mut m) in marks {
        let Some(e) = host.entity(id) else { continue };
        let Some(mob) = host.mob(e) else { continue };
        let Some(at) = e.position(host) else { continue };
        if m.how != Fooled::Follows && m.how != Fooled::Flees {
            // Whatever it had in mind, it isn't after it now.
            let _ = mob.set_target(host, None);
            let _ = mob.set_brain_target(host, None);
        }
        if now >= m.until {
            if m.how == Fooled::Hunts {
                let _ = mob.set_aggressive(host, false);
            }
            let _ = mob.stop(host);
            continue;
        }
        let near = |a: [f64; 3], b: [f64; 3], d: f64| (a[0] - b[0]).hypot(a[2] - b[2]) < d;
        if m.how == Fooled::Follows {
            if now % 5 == u64::from(id % 5)
                && let Some(her) = host.entity(m.nue).and_then(|n| n.position(host))
            {
                let _ = mob.look_at(host, [her[0], her[1] + 1.4, her[2]]);
                if near(at, her, 2.5) {
                    let _ = mob.stop(host);
                } else {
                    let _ = mob.move_to(host, her, 1.25);
                }
            }
            kept.insert(id, m);
            continue;
        }
        let fresh = now >= m.moves;
        if fresh || (m.how != Fooled::Hears && near(at, m.spot, 1.8)) {
            m.moves = now + MOVES_EVERY;
            m.spot = somewhere(at, dice(), dice());
            if m.how == Fooled::Hears
                && let Some(level) = host.level(&m.dimension)
            {
                let _ = level.game_event(host, "minecraft:hit_ground", m.spot, GameEventContext::default());
            }
        }
        if m.how != Fooled::Hears && now % 5 == u64::from(id % 5) {
            let hunts = m.how == Fooled::Hunts;
            let _ = mob.set_aggressive(host, hunts);
            let _ = mob.look_at(host, [m.spot[0], m.spot[1] + 1.5, m.spot[2]]);
            let _ = mob.move_to(host, m.spot, if hunts { 1.2 } else { 0.8 });
        }
        kept.insert(id, m);
    }
    if let Ok(mut s) = STATE.lock() {
        s.marks.extend(kept);
    }
}

pub fn forget() {
    if let Ok(mut s) = STATE.lock() {
        *s = State::default();
    }
}

pub const TRIDENT: &str = "lunatic:nue_trident";
const TRIDENT_LEVELS: f32 = 0.05;

/// The trident's own danmaku: a shot from each of its points, closing a little way ahead.
pub fn trident(host: &mut dyn ServerHost, p: &Caster, from: V3, look: V3, me: u32) {
    if !cooled(p.uuid, "nue_trident", Duration::from_millis(700)) {
        return;
    }
    if p.game_mode != 1 && !crate::gun::pay(host, p, TRIDENT_LEVELS) {
        if cooled(p.uuid, "nue_trident_xp", Duration::from_secs(2)) {
            host.action_bar(p.uuid, Text::literal("Needs experience or VEXP"));
        }
        return;
    }
    let side = angle(p.yaw + 90.0, 0.0);
    crate::fire_now(&p.dimension, me, |f| {
        for (i, tint) in [(-1.0, color::RED), (0.0, color::GREEN), (1.0, color::BLUE)] {
            let start = from + side * (0.45 * i);
            let way = (from + look * 12.0 - start).normalize();
            let d = shot_full(form::MEDIUM, tint, 0.4, 5.0, 0, 45, 0);
            f.shot(start, way, 0.0, 1.5, 1.5, 0.0, V3::ZERO, d);
        }
    });
    sound(host, p, "minecraft:item.trident.throw", 1.1);
}

// ---- What a fooled player's client draws ----

/// Within this many blocks of where they were hit.
const REACH: i32 = 48;

/// Block sprites of vanilla's to show in place of others.
pub const SPRITES: [&str; 40] = [
    "carved_pumpkin", "pumpkin_side", "melon_side", "bookshelf", "tnt_side", "hay_block_side", "sponge", "crafting_table_front",
    "furnace_front", "note_block", "red_mushroom_block", "brown_mushroom_block", "honeycomb_block", "diamond_block", "netherrack",
    "end_stone", "cobblestone", "oak_planks", "cherry_planks", "white_wool", "pink_wool", "lime_wool", "emerald_ore", "target_side",
    "beehive_front", "loom_front", "glowstone", "bone_block_side", "prismarine_bricks", "purpur_block", "nether_bricks",
    "gilded_blackstone", "obsidian", "coal_block", "redstone_block", "gold_block", "lapis_block", "bricks", "mossy_cobblestone",
    "soul_sand",
];

/// Items of vanilla's to show in place of others.
pub const ITEMS: [&str; 40] = [
    "carved_pumpkin", "poisonous_potato", "fishing_rod", "pufferfish", "wooden_hoe", "feather", "bucket", "diamond", "bone", "cake",
    "melon_slice", "stick", "ender_pearl", "clock", "saddle", "egg", "rotten_flesh", "golden_sword", "iron_shovel", "bow", "apple",
    "string", "blaze_rod", "slime_ball", "book", "painting", "minecart", "oak_boat", "flint_and_steel", "shears", "cookie", "carrot",
    "ghast_tear", "nether_star", "tnt", "cactus", "oak_sapling", "sponge", "leather_boots", "name_tag",
];

fn mix(mut x: u64) -> u64 {
    x = (x ^ (x >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    x ^ (x >> 31)
}

fn hash(salt: u64, what: &impl std::hash::Hash) -> u64 {
    use std::hash::Hasher;
    let mut h = std::collections::hash_map::DefaultHasher::new();
    what.hash(&mut h);
    mix(h.finish() ^ salt)
}

/// The eyes' seed while they are fooled, else 0.
static SALT: AtomicU64 = AtomicU64::new(0);
static UNTIL: Mutex<Option<Instant>> = Mutex::new(None);
/// Whether the sections drawn now are the fooled ones.
static SHOWN: AtomicBool = AtomicBool::new(false);

struct Scene {
    middle: [i32; 3],
    /// Each state that is a full opaque cube, and the sprite it shows.
    cubes: HashMap<BlockState, u8>,
}

static SCENE: RwLock<Option<Arc<Scene>>> = RwLock::new(None);

pub fn receive(bytes: &[u8]) {
    let Some(salt) = bytes.first_chunk::<8>().map(|b| u64::from_le_bytes(*b)) else { return };
    if let Ok(mut u) = UNTIL.lock() {
        *u = Some(Instant::now() + PLAYER_FOR);
        SALT.store(salt.max(1), Ordering::Relaxed);
    }
}

/// Each client tick: the sections near are meshed again as it starts and as it ends.
pub fn client_tick(host: &mut dyn ClientHost) {
    let salt = SALT.load(Ordering::Relaxed);
    if salt == 0 {
        return;
    }
    let over = UNTIL.lock().map_or(true, |u| u.is_none_or(|t| Instant::now() >= t));
    if over {
        clear();
        host.refresh_render_visibility();
    } else if !SHOWN.load(Ordering::Relaxed) {
        let Some(camera) = host.camera() else { return };
        let states = host.block_states();
        let mut cubes = HashMap::new();
        for block in host.block_keys() {
            for state in states.states_of(block).iter().flat_map(|r| r.iter()) {
                if states.is_solid_render(state) == Some(true) {
                    cubes.insert(state, (hash(salt, &state) % SPRITES.len() as u64) as u8);
                }
            }
        }
        let middle = camera.position.map(|v| v.floor() as i32);
        if let Ok(mut s) = SCENE.write() {
            *s = Some(Arc::new(Scene { middle, cubes }));
        }
        SHOWN.store(true, Ordering::Relaxed);
        host.refresh_render_visibility();
    }
}

/// Their eyes are their own again (also as they leave the world).
pub fn clear() {
    SALT.store(0, Ordering::Relaxed);
    SHOWN.store(false, Ordering::Relaxed);
    if let Ok(mut u) = UNTIL.lock() {
        *u = None;
    }
    if let Ok(mut s) = SCENE.write() {
        *s = None;
    }
}

/// On a block nobody sees: its answer changing has the game mesh its sections again.
pub struct Unseen;

impl BlockPart for Unseen {
    fn block_subscribed(&self) -> &'static [Option<HookId>] {
        &[Some(HookId::BlockRenderVisibility)]
    }
    fn block_render_visibility(&self, _: &dyn ClientHost, event: &mut BlockRenderVisibilityEvent) {
        if SHOWN.load(Ordering::Relaxed) {
            event.hidden = true;
        }
    }
}

/// Another block's sprite over each open face of a full block, a hair in front of it. The quad
/// belongs to the open block's cell, so it never leaves the section.
pub struct Illusion;

/// A face's way out of the block behind it, and the axes across it: `u` x `v` is that way.
const FACES: [([i32; 3], [i32; 3], [i32; 3], u32); 6] = [
    ([0, 1, 0], [1, 0, 0], [0, 0, -1], 255),
    ([0, -1, 0], [1, 0, 0], [0, 0, 1], 128),
    ([0, 0, 1], [1, 0, 0], [0, 1, 0], 204),
    ([0, 0, -1], [-1, 0, 0], [0, 1, 0], 204),
    ([1, 0, 0], [0, 0, -1], [0, 1, 0], 153),
    ([-1, 0, 0], [0, 0, 1], [0, 1, 0], 153),
];
const HAIR: f32 = 0.008;

/// The corners of the face looking `n` at the foot of the open cell `cell`, round it from outside.
fn corners(cell: [i32; 3], n: [i32; 3], u: [i32; 3], v: [i32; 3]) -> [[f32; 3]; 4] {
    [(0, 0), (1, 0), (1, 1), (0, 1)].map(|(a, b)| {
        std::array::from_fn(|k| {
            let across = |way: i32, t: i32| if way > 0 { t } else if way < 0 { 1 - t } else { 0 };
            let along = across(u[k], a) + across(v[k], b);
            let depth = match n[k] {
                1 => HAIR,
                -1 => 1.0 - HAIR,
                _ => 0.0,
            };
            (cell[k] + along) as f32 + depth
        })
    })
}

impl SectionGeometry for Illusion {
    fn add(&self, origin: [i32; 3], context: &mut dyn SectionGeometryContext) {
        if !SHOWN.load(Ordering::Relaxed) {
            return;
        }
        let Some(scene) = SCENE.read().ok().and_then(|s| s.clone()) else { return };
        if (0..3).any(|k| (origin[k] + 8 - scene.middle[k]).abs() > REACH) {
            return;
        }
        let names = SPRITES.map(|s| format!("minecraft:block/{s}"));
        for i in 0..4096 {
            let cell = [i & 15, i >> 8, i >> 4 & 15];
            let at: [i32; 3] = std::array::from_fn(|k| origin[k] + cell[k]);
            if scene.cubes.contains_key(&context.level().block_state(at)) {
                continue;
            }
            let mut light = None;
            for (n, u, v, shade) in FACES {
                let behind: [i32; 3] = std::array::from_fn(|k| at[k] - n[k]);
                let Some(&sprite) = scene.cubes.get(&context.level().block_state(behind)) else { continue };
                let light = *light.get_or_insert_with(|| {
                    [LightLayer::Sky, LightLayer::Block].map(|l| context.level().brightness(l, at).clamp(0, 15) as u8)
                });
                let quad = SectionQuad {
                    positions: corners(cell, n, u, v),
                    uvs: [[0.0, 1.0], [1.0, 1.0], [1.0, 0.0], [0.0, 0.0]],
                    color: 0xFF00_0000 | shade << 16 | shade << 8 | shade,
                    light,
                    translucent: false,
                };
                if !context.add(&names[sprite as usize], quad) {
                    return;
                }
            }
        }
    }
}

thread_local! {
    static LOOKING: Cell<bool> = const { Cell::new(false) };
}

/// The item drawn in place of `item` while their eyes are fooled. Asked again for that one's own
/// model, it answers none: call [`looked`] after.
pub fn seems(item: &str) -> Option<String> {
    let salt = SALT.load(Ordering::Relaxed);
    if salt == 0 || item == "minecraft:air" || LOOKING.replace(true) {
        return None;
    }
    Some(format!("minecraft:{}", ITEMS[(hash(salt, &item) % ITEMS.len() as u64) as usize]))
}

pub fn looked() {
    LOOKING.set(false);
}

thread_local! {
    static NAMING: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Whether a name is about to be shuffled. The game is then asked for the true one, and that
/// inner question is answered no; [`name`] ends it.
pub fn naming() -> bool {
    SALT.load(Ordering::Relaxed) != 0 && !NAMING.replace(true)
}

/// A name with its letters shuffled, while their eyes are fooled.
pub fn name(name: String) -> String {
    NAMING.set(false);
    match SALT.load(Ordering::Relaxed) {
        0 => name,
        salt => scramble(&name, salt),
    }
}

fn scramble(name: &str, salt: u64) -> String {
    let mut letters: Vec<char> = name.chars().filter(|c| !c.is_whitespace()).collect();
    let mut x = hash(salt, &name);
    for i in (1..letters.len()).rev() {
        x = mix(x.wrapping_add(0x9E37_79B9_7F4A_7C15));
        letters.swap(i, (x % (i as u64 + 1)) as usize);
    }
    let mut next = letters.into_iter();
    name.chars().map(|c| if c.is_whitespace() { c } else { next.next().unwrap_or(c) }).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn asking_for_the_true_name_does_not_shuffle_it_twice() {
        assert!(!naming());
        SALT.store(7, Ordering::Relaxed);
        assert!(naming());
        assert!(!naming());
        assert_ne!(name("Diamond Sword".into()), "Diamond Sword");
        assert!(naming());
        SALT.store(0, Ordering::Relaxed);
        assert_eq!(name("Diamond Sword".into()), "Diamond Sword");
    }

    #[test]
    fn each_kind_is_fooled_its_own_way() {
        assert_eq!(fooled("minecraft:zombie"), Fooled::Hunts);
        assert_eq!(fooled("minecraft:cow"), Fooled::Follows);
        assert_eq!(fooled("minecraft:villager"), Fooled::Flees);
        assert_eq!(fooled("minecraft:warden"), Fooled::Hears);
    }

    #[test]
    fn what_is_not_there_is_never_beside_it() {
        for i in 0..64 {
            let p = somewhere([10.0, 64.0, -3.0], i as f32 / 64.0, i as f32 / 64.0);
            let d = (p[0] - 10.0).hypot(p[2] + 3.0);
            assert!((6.99..14.01).contains(&d) && p[1] == 64.0);
        }
    }

    #[test]
    fn a_name_keeps_its_letters_and_its_spaces() {
        let s = scramble("Diamond Pickaxe", 99);
        assert_ne!(s, "Diamond Pickaxe");
        assert_eq!(s.find(' '), Some(7));
        let sorted = |s: &str| {
            let mut c: Vec<char> = s.chars().collect();
            c.sort_unstable();
            c
        };
        assert_eq!(sorted(&s), sorted("Diamond Pickaxe"));
        assert_eq!(s, scramble("Diamond Pickaxe", 99), "the same each frame");
    }

    #[test]
    fn faces_look_out_and_stay_in_their_cell() {
        for (n, u, v, _) in FACES {
            let c = corners([15, 0, 7], n, u, v);
            let sub = |a: [f32; 3], b: [f32; 3]| [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
            let (a, b) = (sub(c[1], c[0]), sub(c[2], c[1]));
            let cross = [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]];
            assert!((0..3).all(|k| (cross[k] - n[k] as f32).abs() < 1e-4), "{n:?} {cross:?}");
            for p in c {
                assert!((0..3).all(|k| (0.0..=16.0).contains(&p[k])));
                // Against the block behind it: below for a top face, above for a bottom one.
                let k = (0..3).find(|&k| n[k] != 0).unwrap();
                let base = [15.0, 0.0, 7.0][k];
                assert!((p[k] - if n[k] > 0 { base } else { base + 1.0 }).abs() < 0.01);
            }
        }
    }

    #[test]
    fn eyes_are_fooled_once_told_and_no_longer_once_cleared() {
        assert_eq!(name("Bow".into()), "Bow");
        receive(&5u64.to_le_bytes());
        assert!(seems("minecraft:stone").is_some());
        assert!(seems("minecraft:stone").is_none(), "its stand-in is drawn as itself");
        looked();
        clear();
        assert!(seems("minecraft:stone").is_none());
    }
}
