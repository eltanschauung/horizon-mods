//! Touhou Items Mod (Itutu no Nandai MOD+, by kuro-anco) for Horizon: danmaku and spell cards.
//! A port for personal use; the original's art is in the content mod `thkaguyamod`.
//!
//! Danmaku are not entities here. The server keeps every shot of a level, moves it as
//! `EntityTHShot` did and settles what it hits; each client is told a shot once, as it is fired,
//! runs the same motion and draws it facing the camera. Spell cards are scripts the server runs a
//! tick at a time for whoever cast them.
//!
//! The Giga Torch (`torch.rs`) is Torchmaster's Mega Torch, by Xalcon (MIT), brought in here.

mod combo;
mod enchants;
mod endure;
mod rope;
mod cards;
pub mod eye;
mod gen_info;
#[cfg(test)]
mod gen_test;
#[rustfmt::skip]
#[allow(non_camel_case_types, non_snake_case, unused)]
mod gen_cards;
mod glow;
mod gun;
pub mod scope;
pub mod nue;
mod meiling;
mod murasa;
mod props;
mod yuyuko;
mod moved;
mod way;
mod turret;
mod wrench;
pub mod sakuya;
mod foreign;
mod junko;
mod pearl;
mod momiji;
mod items;
mod pattern;
mod rt;
mod sdk;
mod seiga;
pub mod seija;
mod cirno;
mod signature;
mod scan;
mod study;
mod tome;
mod shot;
mod torch;
mod vec;
mod vexp;
mod vexp_rest;
mod youmu;
mod cardfolk;
mod yoshika;
mod bug_models;
mod bugs;
mod company;
mod wriggle;
mod chen;
pub mod dive;
mod iku;
mod joon;
mod charge;
mod suwako;
mod tenshi;
mod ran;
mod orbs;
mod nitori;
mod spark;

use std::collections::{HashMap, HashSet};
use std::sync::{LazyLock, Mutex};

use crate::sdk::{Caster, SpellHost, block_id};
use mod_api::{
    BlockEntityPart, BlockEntityTickEvent, BlockEntityTicksEvent, BlockPart, ClientHost,
    ClientLevelUnloadEvent, ClientPacketEvent, ClientTickPostEvent, EntityJoinLevelEvent, Flow,
    HookId, Hooks, Host, HostSide, HostTransaction, HurtEnemyEvent, InteractionResult,
    InventoryTickEvent, ItemPart, ItemPlace, ItemResource, LevelTickPostEvent,
    LivingEntityUseItemFinishEvent, PotentialSpawnsEvent, Registrar, RegistrationContext,
    ReleaseUsingEvent, RightClickBlockEvent, ServerHost, ServerTickEvent,
    SubmitCustomGeometryEvent, Text, TooltipEvent, UseItemEvent, VillageSiegeEvent,
    LevelRandomHost, LivingIncomingDamageEvent,
    WorldDrawContext,
};

use cards::{Actor, Card, Ctx, card_position};
use gen_info::GenInfo;
use pattern::Fire;
use rt::{Cx, EH, Ent, Hit, SH, World};
use shot::{Batch, Phase, Shot, form, laser, shot_full, special};
use vec::{Rng, V3, angle, v3};

#[derive(Default)]
struct Mod;

const CHANNEL: &str = "thkaguyamod_native:shots";
/// How far a spell card looks for its target, as `checkSpellCardDeclaration` did.
const TARGET_RANGE: f64 = 32.0;

// ---- The server's side ----

/// What a cast runs: a hand-ported card and its two numbers, or a translated one and its state
/// (made at its first tick, as its constructor needs the world).
enum Script {
    Hand(Card, [f32; 2]),
    Gen(&'static GenInfo, Option<gen_cards::State>),
}

/// A spell card being cast.
struct Cast {
    script: Script,
    user: u128,
    user_entity: u32,
    dimension: String,
    time: i32,
    level: i32,
    /// Ticks it lasts: a translated card may change it (`setEndTime`).
    end: i32,
    target: Option<u32>,
    /// The target as last seen: once it dies a card goes on at it, as the original's keeps its
    /// `EntityLivingBase` (a script's `target != null` stays true).
    last_target: Option<Ent>,
    target_point: V3,
    card_pos: V3,
    card_yaw: f32,
    /// How hard its shots hit: [`tome::CARD_WEAK`] from Patchouli's Grimoire, more charged by Junko.
    power: f32,
}

/// Entities casting a weakened or charged card now, and its power.
static CARD_POWER: LazyLock<Mutex<HashMap<u32, f32>>> = LazyLock::new(Default::default);

fn card_power(s: &Shot) -> f32 {
    let bloom = yuyuko::bloom(s.owner) * junko::holding(s.owner);
    if !s.card {
        return bloom;
    }
    CARD_POWER.lock().ok().and_then(|w| w.get(&s.owner).copied()).unwrap_or(1.0) * bloom
}

struct Server {
    shots: HashMap<String, Vec<Shot>>,
    casts: Vec<Cast>,
    /// Shots fired by items between ticks, by level: the next tick sends them.
    queued: Vec<(String, Shot)>,
    next_id: u32,
    rng: Rng,
    /// Shots that hang in Sakuya's stopped time, by id.
    hung: HashSet<u32>,
}

static SERVER: LazyLock<Mutex<Server>> = LazyLock::new(|| {
    let seed = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(1, |d| d.as_nanos() as u64);
    Mutex::new(Server {
        shots: HashMap::new(),
        casts: Vec::new(),
        queued: Vec::new(),
        next_id: 1,
        rng: Rng::new(seed),
        hung: HashSet::new(),
    })
});

/// A limited card's id is its card's and this: the dolls' cards, of a few uses.
const LIMITED: &str = "_limited";
/// How many times a limited card casts.
pub const LIMITED_USES: u32 = 16;

/// A use off the limited card `used` in a hand of `player`; at its last, it is gone. While a player
/// acts the game holds their own slots swapped in (the equipment calls read a stale copy), so the
/// slot holding this very stack is changed where it is; the equipment is the fallback.
fn wear(
    host: &mut dyn ServerHost,
    player: &Caster,
    hand: mod_api::Hand,
    used: &mod_api::ItemStack,
) {
    let place = ItemPlace::PlayerHand {
        player: player.uuid,
        hand,
    };
    let broke = used.damage() + 1 >= LIMITED_USES;
    let _ = host
        .transaction(|host, tx| {
            if place.stack(host).as_ref() != Some(used) {
                return Err(());
            }
            let changed = if broke {
                place.extract(host, tx, &ItemResource::of(used), 1) == 1
            } else {
                place.edit(host, tx, |stack| stack.set_damage(used.damage() + 1))
            };
            changed.then_some(()).ok_or(())
        })
        .inspect(|_| {
            if broke && let Some(level) = host.level(&player.dimension) {
                level.play_sound(
                    host,
                    "minecraft:entity.item.break",
                    player.position,
                    mod_api::SoundSource::Players,
                    1.0,
                    1.0,
                );
            }
        });
}

/// Gensokyo Flight tags a player whose heart has Range (Patchouli's).
const RANGE_TAG: &str = "gensokyo_flight.special.range";

/// Players' new shots, their cards' included, each looked at once: a Range owner's reach further.
fn reach_further(host: &dyn ServerHost, shots: &mut [Shot]) {
    let mut ranged: HashMap<u32, bool> = HashMap::new();
    for s in shots.iter_mut().filter(|s| !s.ranged) {
        s.ranged = true;
        if !s.by_player {
            continue;
        }
        let range = *ranged.entry(s.owner).or_insert_with(|| {
            host.entity(s.owner).and_then(|e| e.tags(host)).is_some_and(|t| t.iter().any(|t| t == RANGE_TAG))
        });
        if range {
            s.reach_further();
        }
    }
}

/// A weakened spell card from Patchouli's Grimoire (`tome`), cast as a spell card item casts it.
pub(crate) fn tome_cast(host: &mut dyn ServerHost, player: &Caster, info: &'static GenInfo) -> bool {
    if SERVER.lock().is_ok_and(|s| s.casts.iter().any(|c| c.user == player.uuid)) {
        return false;
    }
    let (target, target_point) = match find_target(host, player) {
        Some((t, at)) => (Some(t), at),
        None => (None, ahead(&actor(player))),
    };
    let user = actor(player);
    let power = tome::CARD_WEAK * cardfolk::bonus(host, player.entity_id as u32, info.item);
    let Ok(mut server) = SERVER.lock() else { return false };
    server.casts.push(Cast {
        script: Script::Gen(info, None),
        user: player.uuid,
        user_entity: player.entity_id as u32,
        dimension: player.dimension.clone(),
        time: 0,
        level: 2,
        end: tome::card_end(info.end),
        target,
        last_target: None,
        target_point,
        card_pos: card_position(&user),
        card_yaw: user.yaw,
        power,
    });
    CARD_POWER.lock().ok().map(|mut w| w.insert(player.entity_id as u32, power));
    true
}

/// Whether `player` has a card going.
pub(crate) fn declared(player: u128) -> bool {
    SERVER.lock().is_ok_and(|s| s.casts.iter().any(|c| c.user == player))
}

/// The card the player with entity id `entity` is casting: its item, name and level.
pub(crate) fn casting(entity: u32) -> Option<(&'static str, &'static str, i32)> {
    let s = SERVER.lock().ok()?;
    s.casts.iter().find(|c| c.user_entity == entity).map(|c| match &c.script {
        Script::Hand(card, _) => (card.info().item, card.info().name, card.info().need_level),
        Script::Gen(info, _) => (info.item, info.name, info.need),
    })
}

/// The card Touhou Mobs numbers `n`: the original's number, or 1000 more than one of Gensokyo's own
/// (whose 300s SPELLCARD PLUS uses too).
pub(crate) fn card_numbered(n: u32) -> Option<(&'static str, &'static str, i32)> {
    let own = match n {
        1300 => Some("spell_card_double_spark"),
        1302 => Some("spell_card_curse_of_dreams_and_reality"),
        1303 => Some("spell_card_mesh_light_darkness"),
        300.. => return None,
        _ => None,
    };
    let hand = cards::CARDS.into_iter().map(|c| c.info()).find(|i| own.is_none() && i.number == n).map(|i| (i.item, i.name, i.need_level));
    hand.or_else(|| gen_info::GEN.iter().find(|g| own.map_or(g.number == n as i32, |o| g.item == o)).map(|g| (g.item, g.name, g.need)))
}

/// A card Patchouli copied (`study`), cast at full strength and length.
pub(crate) fn copied_cast(host: &mut dyn ServerHost, player: &Caster, item: &str) -> bool {
    let id = format!("thkaguyamod:{item}");
    let Some((_, _, end, script)) = script_of(&id) else { return false };
    let (target, target_point) = match find_target(host, player) {
        Some((t, at)) => (Some(t), at),
        None => (None, ahead(&actor(player))),
    };
    let user = actor(player);
    let power = cardfolk::bonus(host, player.entity_id as u32, &id);
    let Ok(mut server) = SERVER.lock() else { return false };
    server.casts.push(Cast {
        script,
        user: player.uuid,
        user_entity: player.entity_id as u32,
        dimension: player.dimension.clone(),
        time: 0,
        level: 2,
        end,
        target,
        last_target: None,
        target_point,
        card_pos: card_position(&user),
        card_yaw: user.yaw,
        power,
    });
    CARD_POWER.lock().ok().map(|mut w| w.insert(player.entity_id as u32, power));
    true
}

/// Fires what `f` fires from an item, by entity `owner`, in `dimension`.
fn fire_now(dimension: &str, owner: u32, f: impl FnOnce(&mut Fire)) -> Vec<u32> {
    let Ok(mut server) = SERVER.lock() else {
        return Vec::new();
    };
    let mut ids = Vec::new();
    let mut out = Vec::new();
    f(&mut Fire {
        out: &mut out,
        rng: &mut server.rng,
    });
    let fired = out.len();
    wriggle::better(owner, &mut out, &mut server.rng);
    let boost = enchants::current();
    for (i, mut shot) in out.into_iter().enumerate() {
        boost.apply(&mut shot);
        shot.owner = owner;
        shot.by_player = true;
        shot.dirty = true;
        let shot = server.give_id(shot);
        // What her bugs add goes its own way.
        if i < fired {
            ids.push(shot.id);
        }
        server.queued.push((dimension.to_owned(), shot));
    }
    ids
}

/// Set while a shot of a sort that comes several at once does its harm: the next is not held off by
/// the moment a hurt thing is safe for.
static EACH: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Everyone's shots but `me`'s within `reach` of `at` are gone.
fn wipe(dimension: &str, at: V3, reach: f64, me: u32) {
    let Ok(mut server) = SERVER.lock() else { return };
    let gone = |s: &Shot| s.owner != me && (s.pos - at).length() <= reach;
    if let Some(shots) = server.shots.get_mut(dimension) {
        shots.iter_mut().filter(|s| gone(s)).for_each(|s| s.dead = true);
    }
    server.queued.retain(|(d, s)| d != dimension || !gone(s));
}

/// A roll of 0 up to `n`, not counting it.
fn roll(n: u32) -> u32 {
    SERVER.lock().map_or(0, |mut s| s.rng.int(n))
}

fn actor(p: &Caster) -> Actor {
    Actor {
        pos: V3::from_array(p.position),
        eye_height: f64::from(p.eye_height),
        yaw: p.yaw,
        pitch: p.pitch,
    }
}

/// Experience points in all, at `level` and `progress` into the next, as vanilla counts them.
fn total_xp(level: i32, progress: f32) -> i32 {
    let l = f64::from(level);
    let base = match level {
        ..=16 => l * l + 6.0 * l,
        17..=31 => 2.5 * l * l - 40.5 * l + 360.0,
        _ => 4.5 * l * l - 162.5 * l + 2220.0,
    };
    let next = match level {
        ..=15 => 2 * level + 7,
        16..=30 => 5 * level - 38,
        _ => 9 * level - 158,
    };
    (base + f64::from(progress) * f64::from(next)) as i32
}

/// Animals and villagers. A player's attacks reach them, but look for something else to go after
/// first; the danmaku of mobs leaves them be.
pub(crate) fn passive(kind: &str) -> bool {
    const PASSIVE: [&str; 28] = [
        "cow",
        "pig",
        "sheep",
        "chicken",
        "horse",
        "donkey",
        "mule",
        "rabbit",
        "villager",
        "wandering_trader",
        "cat",
        "wolf",
        "parrot",
        "fox",
        "bee",
        "axolotl",
        "goat",
        "llama",
        "turtle",
        "frog",
        "camel",
        "sniffer",
        "armadillo",
        "mooshroom",
        "ocelot",
        "panda",
        "polar_bear",
        "strider",
    ];
    let name = kind.rsplit(':').next().unwrap_or(kind);
    PASSIVE.contains(&name)
}

/// Where the segment from `a` along `d` (a unit vector, up to `reach`) enters the box, if it does.
fn ray_box(a: V3, d: V3, reach: f64, b: [[f64; 3]; 2]) -> Option<f64> {
    let (mut near, mut far) = (0.0f64, reach);
    for (o, v, lo, hi) in [
        (a.x, d.x, b[0][0], b[1][0]),
        (a.y, d.y, b[0][1], b[1][1]),
        (a.z, d.z, b[0][2], b[1][2]),
    ] {
        if v.abs() < 1e-12 {
            if o < lo || o > hi {
                return None;
            }
        } else {
            let (t0, t1) = ((lo - o) / v, (hi - o) / v);
            near = near.max(t0.min(t1));
            far = far.min(t0.max(t1));
            if near > far {
                return None;
            }
        }
    }
    Some(near)
}

fn grow(b: [[f64; 3]; 2], by: f64) -> [[f64; 3]; 2] {
    [
        [b[0][0] - by, b[0][1] - by, b[0][2] - by],
        [b[1][0] + by, b[1][1] + by, b[1][2] + by],
    ]
}

fn middle(b: [[f64; 3]; 2]) -> V3 {
    v3(
        (b[0][0] + b[1][0]) / 2.0,
        (b[0][1] + b[1][1]) / 2.0,
        (b[0][2] + b[1][2]) / 2.0,
    )
}

/// The living things of a level, with their boxes.
fn bodies(host: &mut dyn ServerHost, dimension: &str) -> Vec<(u32, String, [[f64; 3]; 2])> {
    sdk::entities(host, dimension)
        .into_iter()
        .filter_map(|(id, kind, _)| {
            // Alive only in name.
            if kind == "minecraft:armor_stand" || turret::is_body(id) {
                return None;
            }
            let e = host.entity(id)?;
            host.living(e)?;
            Some((id, kind, e.bounding_box(host)?))
        })
        .collect()
}

/// A laser's hit: it counts though another just did, which would have swallowed one no stronger,
/// and takes nothing from the next.
pub(crate) fn beam_hurt(host: &mut dyn ServerHost, dimension: &str, victim: u32, damage: f32, by: u32) {
    let Some(e) = host.entity(victim) else { return };
    let cooldown = e.damage_cooldown_time(host).unwrap_or(0);
    let _ = e.set_damage_cooldown_time(host, 0);
    let _ = host.hurt_in(dimension, victim, damage, "minecraft:thrown", Some(by));
    let _ = e.set_damage_cooldown_time(host, cooldown);
}

/// Whose tamed animal `id` is.
pub(crate) fn pet_owner(host: &dyn ServerHost, id: u32, kind: &str) -> Option<u128> {
    if !passive(kind) {
        return None;
    }
    host.living(host.entity(id)?)?.owner(host)
}

/// Whether `id` is the tamed animal of the player whose entity is `user`: like their dolls, none of
/// their attacks touches it.
pub(crate) fn own_pet(host: &dyn ServerHost, id: u32, kind: &str, user: u32) -> bool {
    pet_owner(host, id, kind).is_some_and(|o| host.casters().iter().any(|p| p.entity_id as u32 == user && p.uuid == o))
}

/// Before the owner's UUID, on every doll of Alice Dolls that is theirs.
const DOLL_OF_TAG: &str = "alice_dolls.of.";

/// Whose doll `id` is, if it is one and someone's.
fn doll_owner(host: &dyn Host, id: u32, kind: &str) -> Option<u128> {
    if !kind.starts_with("alice_dolls:") {
        return None;
    }
    doll_of(&host.entity(id)?.tags(host)?)
}

fn doll_of(tags: &[String]) -> Option<u128> {
    tags.iter().find_map(|t| u128::from_str_radix(t.strip_prefix(DOLL_OF_TAG)?, 16).ok())
}

/// Where a spell card with no target aims: as far ahead as one is looked for.
fn ahead(user: &Actor) -> V3 {
    let eye = user.pos + v3(0.0, user.eye_height, 0.0);
    let look = user.look();
    eye + v3(look.x * TARGET_RANGE, look.y * TARGET_RANGE, look.z * TARGET_RANGE)
}

/// The living thing right where the caster looks, behind a wall or not.
fn looked_at(host: &mut dyn ServerHost, p: &Caster) -> Option<u32> {
    let user = actor(p);
    let eye = user.pos + v3(0.0, user.eye_height, 0.0);
    bodies(host, &p.dimension)
        .into_iter()
        .filter(|(id, kind, _)| *id != p.entity_id as u32 && pet_owner(host, *id, kind) != Some(p.uuid) && !kind.starts_with("alice_dolls:"))
        .filter_map(|(id, _, b)| Some((ray_box(eye, user.look(), TARGET_RANGE, grow(b, 0.3))?, id)))
        .min_by(|a, b| a.0.total_cmp(&b.0))
        .map(|(_, id)| id)
}

/// The nearest living thing in the caster's sight, as the original picks a spell card's target.
fn find_target(host: &mut dyn ServerHost, p: &Caster) -> Option<(u32, V3)> {
    let user = actor(p);
    let eye = user.pos + v3(0.0, user.eye_height, 0.0);
    let look = user.look();
    let all = bodies(host, &p.dimension);
    let all: Vec<_> = all
        .into_iter()
        .filter(|(id, kind, _)| *id != p.entity_id as u32 && pet_owner(host, *id, kind) != Some(p.uuid) && doll_owner(host, *id, kind) != Some(p.uuid))
        .collect();
    let looked_at = all
        .iter()
        .filter_map(|(id, _, b)| Some((ray_box(eye, look, TARGET_RANGE, grow(*b, 0.3))?, *id, *b)))
        .min_by(|a, b| a.0.total_cmp(&b.0))
        .map(|(_, id, b)| (id, middle(b)));
    looked_at.or_else(|| {
        // Not one exactly: the nearest to the line of sight within AIM_CONE (no player, and no one's
        // doll), an animal or a villager only with nothing else there.
        all.iter()
            .filter(|(_, kind, _)| kind != "minecraft:player" && !kind.starts_with("alice_dolls:"))
            .filter_map(|(id, kind, b)| {
                let to = middle(*b) - eye;
                let d = to.length();
                if !(0.5..=TARGET_RANGE).contains(&d) {
                    return None;
                }
                let cos = (to.x * look.x + to.y * look.y + to.z * look.z) / d;
                (cos >= AIM_CONE.cos()).then_some((!passive(kind), cos, *id, *b))
            })
            .max_by(|a, b| a.0.cmp(&b.0).then(a.1.total_cmp(&b.1)))
            .map(|(_, _, id, b)| (id, middle(b)))
    })
}

/// How far off the line of sight (radians) a spell card still finds its target.
const AIM_CONE: f64 = 0.26;

pub(crate) fn passable(block: &str) -> bool {
    const SOFT: [&str; 30] = [
        "air",
        "water",
        "lava",
        "grass",
        "fern",
        "torch",
        "vine",
        "vines",
        "sapling",
        "rail",
        "button",
        "carpet",
        "sign",
        "kelp",
        "kelp_plant",
        "snow",
        "bush",
        "flower",
        "tulip",
        "poppy",
        "dandelion",
        "orchid",
        "allium",
        "bluet",
        "daisy",
        "cornflower",
        "lily_of_the_valley",
        "mushroom",
        "roots",
        "sprouts",
    ];
    let name = block.split('[').next().unwrap_or(block);
    SOFT.iter().any(|s| name.ends_with(s))
}

/// The face a shot moving `m` strikes first, as Minecraft numbers faces.
fn side_struck(m: V3) -> i32 {
    let (x, y, z) = (m.x.abs(), m.y.abs(), m.z.abs());
    if y >= x && y >= z {
        if m.y < 0.0 { 1 } else { 0 }
    } else if x >= z {
        if m.x < 0.0 { 5 } else { 4 }
    } else if m.z < 0.0 {
        3
    } else {
        2
    }
}

/// The engine's own block-hit specials (`EntityTHShot.blockHitSpecialProcess`): bouncing shots.
fn bounce(s: &mut Shot) -> bool {
    let (times, next) = match s.special {
        40 => (2, 0),
        41 => (3, 40),
        42 => (4, 41),
        43 => (9999, 43),
        _ => return false,
    };
    s.pos = s.prev;
    s.bound(0.9, times);
    s.special = next;
    s.dirty = true;
    true
}

impl Server {
    fn give_id(&mut self, mut shot: Shot) -> Shot {
        shot.id = self.next_id;
        self.next_id = self.next_id.wrapping_add(1).max(1);
        shot
    }

    /// One tick of a level: shots move and hit, casts fire, helpers act. What clients must hear is
    /// returned.
    fn tick(&mut self, host: &mut dyn ServerHost, dimension: &str) -> Batch {
        let mut batch = Batch::default();
        let has_shots = self.shots.get(dimension).is_some_and(|v| !v.is_empty());
        let has_queued = self.queued.iter().any(|(d, _)| d == dimension);
        let has_casts = self.casts.iter().any(|c| c.dimension == dimension);
        if !has_shots && !has_queued && !has_casts && rt::helpers_in(dimension).is_empty() {
            return batch;
        }
        let players = host.casters();
        let level = host.level(dimension);
        let difficulty = level.and_then(|l| l.difficulty(host)).unwrap_or("normal");
        let bodies = if has_shots {
            bodies(host, dimension)
        } else {
            Vec::new()
        };
        let mut shots = self.shots.remove(dimension).unwrap_or_default();
        let mut i = 0;
        while i < self.queued.len() {
            if self.queued[i].0 == dimension {
                shots.push(self.queued.swap_remove(i).1);
            } else {
                i += 1;
            }
        }
        reach_further(host, &mut shots);
        let seed = u64::from(self.rng.int(u32::MAX)) << 32 | u64::from(self.rng.int(u32::MAX));
        let mut w = World::new(host, dimension, shots, self.next_id);
        sakuya::guide(&*w.host, &mut w.shots, dimension);
        ran::guide(&*w.host, dimension, &mut w.shots, &bodies);
        scan::watch(&w.shots);
        spark::guide(&*w.host, dimension, &mut w.shots);
        iku::watch(&w.shots);

        let halts = sakuya::halts(dimension, &players);
        let mut hung = std::mem::take(&mut self.hung);
        if hung.len() > 8192 {
            hung.clear();
        }

        // Each shot moves, its card's script steering it where it has one; set lasers follow.
        let moving = w.shots.len();
        for i in 0..moving {
            let s = &mut w.shots[i];
            // A set laser goes on with its owner; everyone's shots but hers wait.
            if !halts.is_empty() && !s.dead && s.laser != laser::SET
                && halts.iter().any(|(who, at)| *who != s.owner && (s.pos - *at).length() <= sakuya::REACH)
            {
                s.prev = s.pos;
                s.dirty |= hung.insert(s.id);
                continue;
            }
            if !hung.is_empty() && hung.remove(&s.id) {
                s.dirty = true;
            }
            if w.shots[i].frozen > 0 {
                let s = &mut w.shots[i];
                s.frozen -= 1;
                s.prev = s.pos;
                s.dirty = true;
                continue;
            }
            match w.shots[i].begin() {
                Phase::Gone => w.shots[i].dead = true,
                Phase::Waiting => {}
                Phase::Moving => {
                    let (sp, owner, by_player) =
                        (w.shots[i].special, w.shots[i].owner, w.shots[i].by_player);
                    if gen_cards::owns_special(sp) || sp == rt::special::MUSOU {
                        let owner = w.ent(owner);
                        let mut cx = Cx::new(&mut w, owner, Ent::NONE, V3::ZERO, seed ^ i as u64);
                        cx.by_player = by_player;
                        if sp == rt::special::MUSOU {
                            rt::musou(&mut cx, SH::I(i));
                        } else {
                            gen_cards::special_move(&mut cx, sp, SH::I(i));
                        }
                    } else {
                        w.shots[i].special_motion();
                    }
                    if !w.shots[i].dead {
                        w.shots[i].finish();
                    }
                }
            }
            if w.shots[i].laser == laser::SET && !w.shots[i].dead {
                match rt::anchor_pos(&w, w.shots[i].anchor) {
                    Some(a) => {
                        let s = &mut w.shots[i];
                        let p = a + s.angle * s.set_length + v3(0.0, s.y_offset, 0.0);
                        if p != s.pos {
                            s.pos = p;
                            s.dirty = true;
                        }
                    }
                    None => w.shots[i].dead = true,
                }
            }
        }

        // What reaches a parrying Youmu goes back before it can hit her.
        youmu::parry(&mut w.shots[..moving], &bodies);

        // Everyone's own dolls and tamed animals, by their entity and their owner's: their owner's
        // shots fly through them.
        let own: std::collections::HashSet<(u32, u32)> = bodies
            .iter()
            .filter_map(|(id, kind, _)| {
                let owner = doll_owner(&*w.host, *id, kind).or_else(|| pet_owner(&*w.host, *id, kind))?;
                Some((*id, players.iter().find(|p| p.uuid == owner)?.entity_id as u32))
            })
            .collect();
        // What each hits: living things (never their own user, nor for a mob's
        // shots animals and villagers), then blocks.
        for i in 0..moving {
            let s = w.shots[i].clone();
            if s.dead || !s.solid() || sakuya::stuck(&s) || hung.contains(&s.id) {
                continue;
            }
            let owns = gen_cards::owns_special(s.special);
            if s.laser != laser::NONE {
                let width = f64::from(s.size);
                let dir = rt::jnorm(s.angle);
                let start = s.pos + dir * width;
                let reach = (s.length - width).max(1e-6);
                for (id, kind, b) in &bodies {
                    if *id == s.owner
                        || own.contains(&(*id, s.owner))
                        || (passive(kind) && !s.by_player)
                        || ray_box(start, dir, reach, grow(*b, width)).is_none()
                    {
                        continue;
                    }
                    if owns {
                        let (owner, target) = (w.ent(s.owner), w.ent(*id));
                        let mut cx = Cx::new(&mut w, owner, Ent::NONE, V3::ZERO, seed ^ i as u64);
                        let _ = gen_cards::special_hit_entity(
                            &mut cx,
                            s.special,
                            SH::I(i),
                            EH::Ent(target),
                        );
                    }
                    w.host.hurt_in(
                        dimension,
                        *id,
                        s.damage_for(s.by_player, difficulty) * card_power(&s),
                        enchants::hit_kind(s.ender, kind),
                        Some(s.owner),
                    );
                }
                continue;
            }
            let mut hit = false;
            if s.form != form::FAMILIAR {
                let travel = s.pos - s.prev;
                let reach = travel.length();
                let dir = if reach > 1e-9 {
                    travel * (1.0 / reach)
                } else {
                    v3(0.0, 1.0, 0.0)
                };
                for (id, kind, b) in &bodies {
                    if *id == s.owner
                        || own.contains(&(*id, s.owner))
                        || (passive(kind) && !s.by_player && !gun::hits_anything(s.id) && !suwako::hits_anything(s.id) && !nue::is_seed(s.id) && !yoshika::touches(s.id, kind))
                        || ray_box(
                            s.prev,
                            dir,
                            reach.max(1e-6),
                            grow(*b, f64::from(s.size) * 0.5),
                        )
                        .is_none()
                    {
                        continue;
                    }
                    let keep = if owns {
                        let (owner, target) = (w.ent(s.owner), w.ent(*id));
                        let mut cx = Cx::new(&mut w, owner, Ent::NONE, V3::ZERO, seed ^ i as u64);
                        cx.by_player = s.by_player;
                        gen_cards::special_hit_entity(&mut cx, s.special, SH::I(i), EH::Ent(target))
                            .unwrap_or(false)
                    } else {
                        if s.special == special::WIND
                            && let Some(e) = w.host.entity(*id)
                        {
                            let v = e.velocity(w.host).unwrap_or([0.0; 3]);
                            let m = s.motion * 1.7;
                            e.set_velocity(w.host, [v[0] + m.x, v[1] + m.y + 2.0, v[2] + m.z]);
                        }
                        if s.special == special::IGNITE
                            && let Some(e) = w.host.entity(*id)
                            && e.fire_immune(w.host) != Some(true)
                        {
                            let _ = e.set_remaining_fire_ticks(w.host, 80);
                        }
                        false
                    };
                    let damage = seiga::on_hit(s.id, s.owner, *id, kind, s.damage_for(s.by_player, difficulty)) * card_power(&s);
                    if cirno::freezes(s.id)
                        && let Some(e) = w.host.entity(*id)
                    {
                        let _ = e.set_ticks_frozen(w.host, cirno::FROZEN);
                        if let (Some(l), Some(key)) = (w.host.living(e), w.host.effect_key("minecraft:slowness")) {
                            l.add_effect(w.host, &mod_api::ActiveEffect::new(key, cirno::FREEZE_TICKS, 9, false, true, true));
                        }
                    }
                    seija::hit(w.host, s.id, *id);
                    wrench::hit(s.id, s.owner, *id, kind);
                    nue::hit(w.host, s.id, s.owner, *id, kind, dimension);
                    yoshika::hit(s.id, s.owner, *id, kind);
                    wriggle::hit(s.id, *id);
                    // Nue's seeds only fool an animal, and Yoshika's claws only turn a villager.
                    if !(passive(kind) && nue::is_seed(s.id) || yoshika::touches(s.id, kind)) {
                        // Those thrown several at once each count.
                        EACH.store(matches!(s.form, form::ORB | form::SILVER), std::sync::atomic::Ordering::Relaxed);
                        w.host.hurt_in(
                            dimension,
                            *id,
                            damage,
                            enchants::hit_kind(s.ender, kind),
                            Some(s.owner),
                        );
                        EACH.store(false, std::sync::atomic::Ordering::Relaxed);
                    }
                    if !keep {
                        w.shots[i].dead = true;
                    }
                    hit = true;
                    break;
                }
            }
            if hit || w.shots[i].dead {
                continue;
            }
            let Some(l) = level else { continue };
            let at = [
                s.pos.x.floor() as i32,
                s.pos.y.floor() as i32,
                s.pos.z.floor() as i32,
            ];
            if !block_id(w.host, l, at).is_some_and(|b| !passable(&b)) {
                continue;
            }
            let keep = if owns {
                let owner = w.ent(s.owner);
                let h = Hit {
                    present: true,
                    entity: EH::None,
                    side: side_struck(s.motion),
                    at: s.pos,
                    bx: at[0],
                    by: at[1],
                    bz: at[2],
                };
                let mut cx = Cx::new(&mut w, owner, Ent::NONE, V3::ZERO, seed ^ i as u64);
                cx.by_player = s.by_player;
                gen_cards::special_hit_block(&mut cx, s.special, SH::I(i), h).unwrap_or(false)
            } else if s.form == form::SILVER {
                sakuya::stick(w.host, dimension, &mut w.shots[i]);
                true
            } else {
                bounce(&mut w.shots[i])
            };
            if !keep {
                w.shots[i].dead = true;
            }
        }

        // What went past a stealing Junko without hitting anything is hers.
        junko::steal(&mut w.shots[..moving], dimension);

        // The casts of this level fire.
        let mut casts = std::mem::take(&mut self.casts);
        let rng = &mut self.rng;
        casts.retain_mut(|cast| {
            if cast.dimension != dimension {
                return true;
            }
            let Some(p) = players
                .iter()
                .find(|p| p.uuid == cast.user && p.dimension == dimension && p.health > 0.0)
            else {
                return false;
            };
            let mut target = None;
            if cast.target.is_none() {
                cast.target_point = ahead(&actor(p));
            }
            if let Some(id) = cast.target {
                let e = w.ent(id);
                if e.present && e.living && !e.dead {
                    cast.target_point = v3(e.x, e.y + f64::from(e.height) / 2.0, e.z);
                    cast.last_target = Some(e);
                    target = Some(e);
                }
            }
            match &mut cast.script {
                Script::Hand(card, state) => {
                    let user = actor(p);
                    let ctx = Ctx {
                        time: cast.time,
                        level: cast.level,
                        user,
                        target: cast.target_point,
                        target_alive: target.is_some(),
                        card: cast.card_pos,
                        card_yaw: cast.card_yaw,
                    };
                    let mut fired = Vec::new();
                    card.tick(
                        &ctx,
                        state,
                        &mut Fire {
                            out: &mut fired,
                            rng,
                        },
                    );
                    if *card == Card::PerfectFreeze && cast.time == 64 {
                        freeze(&mut w.shots, ctx.pos_user(), &mut fired, rng);
                    }
                    for mut s in fired {
                        s.id = w.give_id();
                        s.owner = cast.user_entity;
                        s.by_player = true;
                        s.card = true;
                        s.dirty = true;
                        w.shots.push(s);
                    }
                    if cast.time % 4 == 0 {
                        w.sounds.push(ctx.pos_user());
                    }
                }
                Script::Gen(info, state) => {
                    let user = w.ent(cast.user_entity);
                    let aim = target
                        .or(cast.last_target.map(|e| Ent { dead: true, ..e }))
                        .unwrap_or(Ent {
                            x: cast.target_point.x,
                            y: cast.target_point.y,
                            z: cast.target_point.z,
                            ..Ent::NONE
                        });
                    let seed = u64::from(rng.int(u32::MAX));
                    let mut cx = Cx::new(&mut w, user, aim, cast.card_pos, seed);
                    cx.time = cast.time;
                    cx.level = cast.level;
                    cx.end = cast.end;
                    cx.need = info.need;
                    cx.number = info.number;
                    cx.by_player = true;
                    if state.is_none() {
                        *state = gen_cards::start(&mut cx, info.class);
                    }
                    let Some(st) = state.as_mut() else {
                        return false;
                    };
                    gen_cards::tick(&mut cx, st);
                    if let Some(end) = cx.new_end {
                        cast.end = end;
                    }
                }
            }
            cast.time += 1;
            cast.time < cast.end
        });
        casts.append(&mut self.casts);
        self.casts = casts;
        if let Ok(mut power) = CARD_POWER.lock() {
            *power = self.casts.iter().filter(|c| c.power != 1.0).map(|c| (c.user_entity, c.power)).collect();
        }

        rt::tick_helpers(&mut w, seed);

        // A sound for each place shots were fired from, a few a tick at most.
        let mut sounds: Vec<V3> = Vec::new();
        for p in std::mem::take(&mut w.sounds) {
            if sounds.len() < 4 && !sounds.iter().any(|q| (*q - p).length() < 2.0) {
                sounds.push(p);
            }
        }
        if let Some(l) = level {
            for p in sounds {
                l.play_sound(
                    w.host,
                    "minecraft:entity.arrow.shoot",
                    p.array(),
                    mod_api::SoundSource::Players,
                    0.6,
                    1.2,
                );
            }
        }

        // Clients hear of every shot new or changed, and of those gone before their time.
        let (shots, next_id) = w.finish();
        self.next_id = next_id;
        let mut kept = Vec::with_capacity(shots.len());
        for mut s in shots {
            if s.dead {
                if s.count <= s.end {
                    batch.gone.push(s.id);
                }
                continue;
            }
            if s.dirty {
                s.dirty = false;
                let mut told = s.clone();
                if hung.contains(&s.id) {
                    // To the clients it is a shot that stands still.
                    (told.motion, told.gravity, told.accel, told.rot_speed) = (V3::ZERO, V3::ZERO, 0.0, 0.0);
                    told.end = told.end.saturating_add(400);
                }
                batch.fired.push(told);
            }
            kept.push(s);
        }
        if !kept.is_empty() {
            self.shots.insert(dimension.to_owned(), kept);
        }
        self.hung = hung;
        rt::sweep_helpers();
        batch
    }
}

/// Perfect Freeze at its sixty-fourth tick: every shot within twenty blocks stops, turns white and
/// faces a random way, to set off again twenty ticks on.
fn freeze(shots: &mut [Shot], at: V3, fired: &mut Vec<Shot>, rng: &mut Rng) {
    for old in shots.iter_mut() {
        let d = old.pos - at;
        if old.dead || d.x.abs() > 20.0 || d.y.abs() > 20.0 || d.z.abs() > 20.0 {
            continue;
        }
        old.dead = true;
        let a = angle(rng.float() * 360.0, rng.float() * 180.0 - 90.0);
        let data = shot_full(
            old.form,
            7,
            old.size,
            old.damage,
            0,
            old.end - old.ticks + 50,
            special::FREEZE,
        );
        fired.push(Shot::new(
            old.pos,
            a,
            0.0,
            pattern::rotate_default(),
            0.0,
            9999,
            1e-4,
            1e-4,
            0.0,
            V3::ZERO,
            data,
        ));
    }
}

// ---- The client's side: the shots it has been told of ----

static CLIENT: LazyLock<Mutex<HashMap<u32, Shot>>> = LazyLock::new(|| Mutex::new(HashMap::new()));

/// The colours the original tints its shots with (`RenderTHShot.colorR/G/B`).
const TINT: [[u8; 3]; 8] = [
    [224, 0, 0],
    [0, 0, 224],
    [0, 224, 0],
    [224, 224, 0],
    [224, 0, 224],
    [0, 224, 224],
    [255, 128, 0],
    [255, 255, 255],
];

/// The sheet of eight colours a form is drawn from, if it is one of those.
fn strip(form: u8) -> Option<&'static str> {
    Some(match form {
        form::SMALL | form::TINY | form::MEDIUM => "thkaguyamod:entity/shot/small",
        form::PEARL => "thkaguyamod:entity/shot/pearl",
        form::CIRCLE => "thkaguyamod:entity/shot/circle",
        form::HEART => "thkaguyamod:entity/shot/heart",
        form::TALISMAN => "thkaguyamod:entity/shot/talisman",
        form::BIG => "thkaguyamod:entity/shot/big",
        _ => return None,
    })
}

const LIGHT: &str = "thkaguyamod:entity/shot/light";

const DANMAKU_SPRITES: [&str; 7] = [
    LIGHT,
    "thkaguyamod:entity/shot/small",
    "thkaguyamod:entity/shot/pearl",
    "thkaguyamod:entity/shot/circle",
    "thkaguyamod:entity/shot/heart",
    "thkaguyamod:entity/shot/talisman",
    "thkaguyamod:entity/shot/big",
];

fn pipeline_name(sprite: &str) -> mod_api::Identifier {
    mod_api::Identifier::parse(&format!(
        "thkaguyamod_native:{}",
        sprite.rsplit('/').next().unwrap()
    ))
    .unwrap()
}

fn draw_sprite(
    host: &dyn ClientHost,
    draw: &mut dyn WorldDrawContext,
    sprite: &str,
    at: V3,
    corners: [V3; 4],
    uv: [f32; 4],
    rgba: [u8; 4],
) {
    let Ok(pipeline) = host.render_assets().render_pipeline(&pipeline_name(sprite)) else {
        return;
    };
    let [u0, v0, u1, v1] = uv.map(|value| value / 16.0);
    let color = u32::from_be_bytes([rgba[3], rgba[0], rgba[1], rgba[2]]);
    let quad = mod_api::PipelineQuad::new(
        corners.map(|offset| (at + offset).array()),
        [[u0, v0], [u0, v1], [u1, v1], [u1, v0]],
        color,
    );
    let _ = draw.pipeline_quads(pipeline, &[quad]);
}

fn draw_shot(
    host: &dyn ClientHost,
    draw: &mut dyn WorldDrawContext,
    partial: f32,
    s: &Shot,
    right: V3,
    up: V3,
) {
    let partial = f64::from(partial);
    let at = s.prev.lerp(s.pos, partial);
    let color = usize::from(s.color % 8);
    let tint = TINT[color];
    // The light it flickers between, two frames.
    let frame = f32::from(u8::from(s.count.rem_euclid(2) == 1)) * 8.0;
    let light_uv = [frame, 0.0, frame + 8.0, 16.0];
    let mut quads: Vec<(&str, [f32; 4], f64, [u8; 4])> = Vec::with_capacity(2);
    if s.count < 0 {
        // Still appearing: a glow that grows.
        let grown = (f64::from((-s.count).min(10)) * 0.3 * f64::from(s.size)).min(1.0);
        quads.push((LIGHT, light_uv, grown, [tint[0], tint[1], tint[2], 128]));
    } else if let Some(sheet) = strip(s.form) {
        let u = color as f32 * 2.0;
        quads.push((
            sheet,
            [u, 0.0, u + 2.0, 16.0],
            f64::from(s.size),
            [255, 255, 255, 255],
        ));
    } else {
        // Light shots, and for now every shape not yet drawn as its own: a tinted glow with a white core.
        let (outer, inner) = if matches!(s.form, form::LIGHT | form::BIG_LIGHT) {
            (2.0, 1.0)
        } else {
            (1.4, 0.7)
        };
        let size = f64::from(s.size);
        quads.push((
            LIGHT,
            light_uv,
            size * outer,
            [tint[0], tint[1], tint[2], 204],
        ));
        quads.push((LIGHT, light_uv, size * inner, [255, 255, 255, 255]));
    }
    for (sprite, uv, half, rgba) in quads {
        let r = right * half;
        let u = up * half;
        draw_sprite(
            host,
            draw,
            sprite,
            at,
            [-r + u, -r - u, r - u, r + u],
            uv,
            rgba,
        );
    }
}

/// Youmu's phantom half: a pale glow with a tail of smaller ones behind it.
fn draw_ghost(host: &dyn ClientHost, draw: &mut dyn WorldDrawContext, at: V3, way: V3, right: V3, up: V3) {
    for (i, (half, alpha)) in [(0.55, 235), (0.42, 170), (0.3, 120), (0.2, 80)].into_iter().enumerate().rev() {
        let at = at - way * (i as f64 * 1.1) + v3(0.0, i as f64 * 0.07, 0.0);
        for (size, rgba) in [(half, [190, 225, 255, alpha]), (half * 0.55, [255, 255, 255, alpha])] {
            let (r, u) = (right * size, up * size);
            draw_sprite(host, draw, LIGHT, at, [-r + u, -r - u, r - u, r + u], [0.0, 0.0, 8.0, 16.0], rgba);
        }
    }
}

/// A laser: a beam of its colour, a white core down its middle, from where it is along the way it
/// faces, as long as it has grown, turned about its length to face the camera.
fn draw_laser(
    host: &dyn ClientHost,
    draw: &mut dyn WorldDrawContext,
    partial: f32,
    s: &Shot,
    forward: V3,
) {
    if s.length <= 0.01 {
        return;
    }
    let partial = f64::from(partial);
    let at = s.prev.lerp(s.pos, partial);
    let d = rt::jnorm(s.angle);
    let side = rt::cross(d, forward);
    let side = if side.length() < 1e-6 {
        rt::cross(d, v3(0.0, 1.0, 0.0))
    } else {
        side
    };
    let side = rt::jnorm(side);
    let end = d * s.length;
    // Form 3 and above are the Master Spark's sort: white light.
    let tint = if s.form >= 3 {
        [255, 255, 255]
    } else {
        TINT[usize::from(s.color % 8)]
    };
    let width = f64::from(s.size.max(0.05));
    // Still appearing: a thin line where it will be.
    let grown = if s.count < 0 { 0.15 } else { 1.0 };
    for (half, rgba) in [
        (width * grown, [tint[0], tint[1], tint[2], 170]),
        (width * 0.45 * grown, [255, 255, 255, 230]),
    ] {
        let r = side * half;
        draw_sprite(
            host,
            draw,
            LIGHT,
            at,
            [-r, -r + end, r + end, r],
            [4.0, 4.0, 4.0, 12.0],
            rgba,
        );
    }
}

/// The card `item` casts: its name, the levels it needs, how long it runs and its script.
fn script_of(item: &str) -> Option<(&'static str, i32, i32, Script)> {
    if let Some(card) = Card::by_item(item) {
        let info = card.info();
        return Some((info.name, info.need_level, info.end, Script::Hand(card, [0.0; 2])));
    }
    let name = item.strip_prefix("thkaguyamod:")?;
    let name = name.strip_suffix(LIMITED).unwrap_or(name);
    gen_info::GEN.iter().find(|g| g.item == name).map(|g| (g.name, g.need, g.end, Script::Gen(g, None)))
}

/// `player` casts the spell card `stack` in their `hand` at whatever living thing is in sight, if
/// they can pay; its shots hit `power` times as hard.
pub(crate) fn declare(
    host: &mut dyn ServerHost,
    player: &Caster,
    hand: mod_api::Hand,
    stack: &mod_api::ItemStack,
    power: f32,
) -> InteractionResult {
    let item = stack.item().id(host);
    let limited = item.strip_prefix("thkaguyamod:").and_then(|i| i.strip_suffix(LIMITED));
    let Some((name, need_level, end, script)) = script_of(&item) else {
        return InteractionResult::Consume;
    };
    let me = player.entity_id as u32;
    let power = power * cardfolk::bonus(host, me, &item) * wriggle::power(me);
    let need_level = if need_level > 0 { ((need_level as f32 * wriggle::price(me)).ceil() as i32).max(1) } else { need_level };
    let Ok(mut server) = SERVER.lock() else {
        return InteractionResult::Consume;
    };
    if server.casts.iter().any(|c| c.user == player.uuid) {
        host.action_bar(
            player.uuid,
            Text::literal("A spell card is already declared"),
        );
        return InteractionResult::Consume;
    }
    let creative = player.free || player.game_mode == 1;
    let hers = item == junko::CARD;
    let spent = hers && !creative && junko::uses(stack.damage()) == 0;
    if spent && !junko::refills(host, me) {
        host.action_bar(player.uuid, Text::literal(format!("Her card is spent: {} PE in an awake heart gives a use back, or experience you pick up", junko::CARD_PE)));
        return InteractionResult::Consume;
    }
    // With nothing in sight it fires all the same, where its user looks.
    let (target, target_point) = match find_target(host, player) {
        Some((t, at)) => (Some(t), at),
        None => (None, ahead(&actor(player))),
    };
    if hers && !creative && !seiga::pay_levels(host, player, junko::CARD_TENTHS, junko::CARD_LEVELS) {
        host.action_bar(player.uuid, Text::literal(format!("{name} needs {:.0} levels", junko::CARD_LEVELS)));
        return InteractionResult::Consume;
    }
    let form = if creative || hers { None } else { vexp::form_pay(host, player.uuid) };
    if form == Some(false) {
        host.action_bar(
            player.uuid,
            Text::literal(format!("{name} needs {} PE", vexp::FORM_PE)),
        );
        return InteractionResult::Consume;
    }
    if !creative && form.is_none() {
        // Kappa Tech's Virtual Experience goes first, and experience pays what it lacks.
        let virtual_levels = vexp::levels(host, player.uuid).min(need_level);
        if player.xp_level < need_level - virtual_levels {
            host.action_bar(
                player.uuid,
                Text::literal(format!("{name} needs {need_level} levels")),
            );
            return InteractionResult::Consume;
        }
        let paid = if virtual_levels > 0 && vexp::take(host, player.uuid, virtual_levels) {
            virtual_levels
        } else {
            0
        };
        let level = (player.xp_level - (need_level - paid)).max(0);
        let progress = player.xp_progress;
        if let Some(p) = host.player(player.uuid) {
            p.set_experience_levels(host, level);
            let points =
                (progress * p.xp_needed_for_next_level(host).unwrap_or(1) as f32) as i32;
            p.set_experience_points(host, points);
        }
    }
    let user = actor(player);
    server.casts.push(Cast {
        script,
        user: player.uuid,
        user_entity: player.entity_id as u32,
        dimension: player.dimension.clone(),
        time: 0,
        level: 2,
        end,
        target,
        last_target: None,
        target_point,
        card_pos: card_position(&user),
        card_yaw: user.yaw,
        power,
    });
    drop(server);
    host.action_bar(player.uuid, Text::literal(name));
    if let Some(l) = host.level(&player.dimension) {
        l.play_sound(
            host,
            "minecraft:entity.illusioner.cast_spell",
            player.position,
            mod_api::SoundSource::Players,
            1.0,
            1.0,
        );
    }
    if hers && !creative {
        seiga::hunger(host, player, junko::CARD_HUNGER);
        if spent && let Some(e) = host.entity(me) {
            let _ = e.add_tag(host, &format!("gensokyo_flight.pe_cost.{}", junko::CARD_PE * 10));
        }
        let place = ItemPlace::PlayerHand { player: player.uuid, hand };
        // The use its heart gave back is the one this cast takes.
        let _ = host.transaction(|host, tx| {
            let same = !spent && place.stack(host).is_some_and(|s| s.item().id(host) == junko::CARD);
            (same && place.edit(host, tx, |s| s.set_damage(stack.damage() + junko::CARD_POINTS))).then_some(()).ok_or(())
        });
    }
    if limited.is_some() && !creative {
        wear(host, player, hand, stack);
    }
    InteractionResult::SuccessServer
}

struct TouhouItem;

impl ItemPart for TouhouItem {
    fn item_subscribed(&self) -> &'static [Option<HookId>] {
        &[
            Some(HookId::UseItem),
            Some(HookId::HurtEnemy),
            Some(HookId::ReleaseUsing),
            Some(HookId::InventoryTick),
            Some(HookId::Tooltip),
            Some(HookId::OnEntitySwing),
            Some(HookId::DamageItem),
        ]
    }
    /// A spell card, used: cast it at whatever living thing is in sight, if its user can pay.
    fn use_item(
        &self,
        host: HostSide<'_>,
        event: &mut UseItemEvent<'_>,
    ) -> Option<InteractionResult> {
        let HostSide::Server(host) = host else {
            return None;
        };
        let item = moved::id(host, event.stack);
        if endure::spent(host, event.stack) {
            return Some(InteractionResult::Fail);
        }
        if let Some(p) = host.acting_caster()
            && charge::waits(host, &p, event.hand, &item)
        {
            return Some(InteractionResult::Consume);
        }
        let paid = gun::paid();
        let used = youmu::used(host, event.hand, &item, event.stack);
        if used || script_of(&item).is_none() {
            let used = used || matches!(items::use_item(host, &item), Flow::Cancel);
            if gun::paid() != paid
                && let Some(p) = host.acting_caster()
            {
                endure::wear(host, &p, event.hand);
            }
            return used.then_some(InteractionResult::Consume);
        }
        let player = host.acting_caster()?;
        let declared = SERVER.lock().ok()?.casts.iter().any(|c| c.user == player.uuid);
        if !declared && junko::is(host, &player) {
            junko::hold(&player, event.hand, &item);
            return Some(InteractionResult::Consume);
        }
        Some(declare(host, &player, event.hand, event.stack, 1.0))
    }

    /// The attack key throws Sakuya's knives in a spread, and Murasa's anchor and
    /// Suwako's ring, sends Ran's shikigami, and lashes Iku's ribbon.
    fn on_entity_swing(&self, host: HostSide<'_>, event: &mut mod_api::OnEntitySwingEvent<'_>) -> Flow {
        if let HostSide::Server(host) = host
            && event.hand == mod_api::Hand::Main
            && let item = moved::id(host, event.stack)
            && (item == sakuya::KNIVES || item == murasa::ANCHOR || item == ran::CARD || item == suwako::RING || item == iku::RIBBON)
            && let Some(p) = host.casters().into_iter().find(|p| Some(p.entity_id) == event.entity)
        {
            if endure::spent(host, event.stack) {
                endure::say(host, &p);
                return Flow::Continue;
            }
            let paid = gun::paid();
            if item == murasa::ANCHOR {
                murasa::swing(host, &p);
            } else if item == ran::CARD {
                ran::seekers(host, &p);
            } else if item == suwako::RING {
                suwako::throw(host, &p);
            } else if item == iku::RIBBON {
                iku::lash(host, &p);
            } else {
                sakuya::throw(host, &p, true, 0);
            }
            if gun::paid() != paid {
                endure::wear(host, &p, mod_api::Hand::Main);
            }
        }
        Flow::Continue
    }

    fn hurt_enemy(&self, host: &mut dyn ServerHost, event: &mut HurtEnemyEvent<'_>) {
        let item = moved::id(host, event.stack);
        items::hurt_enemy(host, &item, event.entity, event.kind);
    }

    /// None of the characters' weapons breaks.
    fn damage_item(&self, host: &mut dyn ServerHost, event: &mut mod_api::DamageItemEvent<'_>) -> Flow {
        event.amount = endure::capped(host, event.stack, event.amount);
        if event.amount <= 0 { Flow::Cancel } else { Flow::Continue }
    }

    fn release_using(&self, host: HostSide<'_>, event: &mut ReleaseUsingEvent<'_>) {
        let HostSide::Server(host) = host else { return };
        let item = moved::id(host, event.stack);
        if items::release(host, &item, event.entity, event.time_left) {
            event.used = true;
        }
    }

    fn inventory_tick(&self, host: &mut dyn ServerHost, event: &mut InventoryTickEvent<'_>) {
        if moved::turn(host, event.slot, event.stack) {
            return;
        }
        if youmu::carried(host, event.slot, event.stack) {
            return;
        }
        items::carried(host, event.slot, event.selected);
    }

    fn tooltip(&self, host: &dyn ClientHost, event: &mut TooltipEvent<'_>) {
        if let Some(line) = torch::tooltip_for(&moved::id(host, event.stack)) {
            event.lines.push((Text::literal(line), 0xFFAAAAAA));
        }
        let lines: &[&str] = match moved::id(host, event.stack).as_str() {
            "lunatic:roukanken" => &["Use and let go at once: a weak arc of danmaku", "Hold and let go: dash, for a quarter level (VEXP first, at double) and 3 food points, saturation first", "Two Swords: use to parry, with no danmaku; your phantom half comes only while you hold this"],
            "lunatic:kogasa_parasol" => &["Use: a fan of danmaku", "Kogasa's surprise attacks do 25% more with it"],
            "lunatic:third_eye" => &["Use: an orb of danmaku", "Where it strikes, a scan shows enemies and chests within 24 blocks and ores within 16, through walls, for 10 seconds"],
            gun::GUN => &["Use: fire, and hold to charge with an awake heart", "Hold attack: look through its scope; scoped shots hit a tenth harder and fly further"],
            momiji::SCIMITAR => &["Use: a tall slice of wind; with a shield in your other hand, raises that instead"],
            suwako::RING => &["Attack: throw it; it comes back by itself", "Use: a ring of danmaku"],
            sakuya::KNIVES => &["Hold use and let go: throw a knife that flies where you look, 7 damage, or 8 after a second", "Attack: throw four in a spread"],
            tenshi::DRILL => &["Hold use: drill what is before you", "Use on the ground: throw it down, and danmaku bursts out"],
            iku::RIBBON => &["Attack: lash out; its end stings most, and the third lash hardest", "Use: wind that bursts where it lands and throws enemies up, and a gust that lifts you"],
            ran::CARD => &["Attack: four shikigami that seek what is before you", "Use: a great one that bursts where it strikes; use again and it bursts at once", "Sneak and use: it flies straight where you look", "They keep after what you last looked at, and find a way round walls"],
            murasa::ANCHOR => &["Attack: throw it, or call it back", "Use: it pulls you to it, faster in water and to walls, for a twentieth of a food point a block, saturation first"],
            junko::CARD => {
                event.lines.push((Text::literal(format!("Charges: {} of {}", junko::uses(event.stack.damage()), junko::CARD_USES)), 0xFFC8_C8D4));
                &["Use: lilies of danmaku that go for what you look at", "Costs 3 levels (VEXP first, at double) and 3 food points", "Experience you pick up recharges it, 20 points a charge; spent, an awake heart gives a use back for 20 PE", "Junko can hold it to charge it further"]
            }
            yuyuko::FAN => {
                event.lines.push((Text::literal(format!("Petals: {} of {}", yuyuko::petals(event.stack), yuyuko::HOLDS)), 0xFFFF_9EC8));
                &["Sneak and use: charge it with VEXP or levels", "Far stronger near Yuyuko's cherry tree"]
            }
            _ => &[],
        };
        event.lines.extend(lines.iter().map(|l| (Text::literal(*l), 0xFFAA_AAAA)));
    }
}

/// The server's word of what Seija turned over.
struct TurnedOver;

impl mod_api::IPayloadHandler for TurnedOver {
    fn handle(&self, bytes: mod_api::PayloadBytes, context: &mut dyn mod_api::IPayloadContext) -> Result<(), mod_api::PayloadHandleError> {
        if context.client_host().is_ok() {
            seija::receive(&bytes.0);
        }
        Ok(())
    }
}

/// The server's word that Nue fooled this player's eyes.
struct FooledEyes;

impl mod_api::IPayloadHandler for FooledEyes {
    fn handle(&self, bytes: mod_api::PayloadBytes, context: &mut dyn mod_api::IPayloadContext) -> Result<(), mod_api::PayloadHandleError> {
        if context.client_host().is_ok() {
            nue::receive(&bytes.0);
        }
        Ok(())
    }
}

/// The server's word of the anchors and trees to draw.
struct Props;

impl mod_api::IPayloadHandler for Props {
    fn handle(&self, bytes: mod_api::PayloadBytes, context: &mut dyn mod_api::IPayloadContext) -> Result<(), mod_api::PayloadHandleError> {
        if context.client_host().is_ok() {
            props::receive(&bytes.0);
        }
        Ok(())
    }
}

/// The server's word of who has which bugs about her.
struct Swarms;

impl mod_api::IPayloadHandler for Swarms {
    fn handle(&self, bytes: mod_api::PayloadBytes, context: &mut dyn mod_api::IPayloadContext) -> Result<(), mod_api::PayloadHandleError> {
        if context.client_host().is_ok() {
            bugs::receive(&bytes.0);
        }
        Ok(())
    }
}

/// The server's word that this player swims through the ground, or no longer does.
struct Dive;

impl mod_api::IPayloadHandler for Dive {
    fn handle(&self, bytes: mod_api::PayloadBytes, context: &mut dyn mod_api::IPayloadContext) -> Result<(), mod_api::PayloadHandleError> {
        if context.client_host().is_ok() {
            dive::receive(&bytes.0);
        }
        Ok(())
    }
}

/// The server's word of who swims through the ground.
struct Swimmers;

impl mod_api::IPayloadHandler for Swimmers {
    fn handle(&self, bytes: mod_api::PayloadBytes, context: &mut dyn mod_api::IPayloadContext) -> Result<(), mod_api::PayloadHandleError> {
        if context.client_host().is_ok() {
            dive::receive_swimmers(&bytes.0);
        }
        Ok(())
    }
}

/// The server's word that this player's empty off hand fires, or no longer does.
struct ChenMay;

impl mod_api::IPayloadHandler for ChenMay {
    fn handle(&self, bytes: mod_api::PayloadBytes, context: &mut dyn mod_api::IPayloadContext) -> Result<(), mod_api::PayloadHandleError> {
        if context.client_host().is_ok() {
            chen::receive(&bytes.0);
        }
        Ok(())
    }
}

/// A click of a possessed Chen's empty off hand.
struct ChenClick;

impl mod_api::IPayloadHandler for ChenClick {
    fn handle(&self, _: mod_api::PayloadBytes, context: &mut dyn mod_api::IPayloadContext) -> Result<(), mod_api::PayloadHandleError> {
        if let Ok(player) = context.player() {
            chen::asked(player.uuid());
        }
        Ok(())
    }
}

/// The server's word of whose eyes this player has.
struct Sight;

impl mod_api::IPayloadHandler for Sight {
    fn handle(&self, bytes: mod_api::PayloadBytes, context: &mut dyn mod_api::IPayloadContext) -> Result<(), mod_api::PayloadHandleError> {
        if context.client_host().is_ok() {
            scope::receive(&bytes.0);
        }
        Ok(())
    }
}

/// A client's word that it looks through the gun's scope, or no more.
struct Scoping;

impl mod_api::IPayloadHandler for Scoping {
    fn handle(&self, bytes: mod_api::PayloadBytes, context: &mut dyn mod_api::IPayloadContext) -> Result<(), mod_api::PayloadHandleError> {
        if let Ok(player) = context.player() {
            scope::asked(player.uuid(), &bytes.0);
        }
        Ok(())
    }
}

/// The server's word of who wears a Closed 3rd Eye.
struct EyeWearers;

impl mod_api::IPayloadHandler for EyeWearers {
    fn handle(&self, bytes: mod_api::PayloadBytes, context: &mut dyn mod_api::IPayloadContext) -> Result<(), mod_api::PayloadHandleError> {
        if context.client_host().is_ok() {
            eye::receive_wearers(&bytes.0);
        }
        Ok(())
    }
}

/// Where an orb of the 3rd Eye struck, and the enemies about there.
struct EyeScan;

impl mod_api::IPayloadHandler for EyeScan {
    fn handle(&self, bytes: mod_api::PayloadBytes, context: &mut dyn mod_api::IPayloadContext) -> Result<(), mod_api::PayloadHandleError> {
        if context.client_host().is_ok() {
            scan::receive(&bytes.0);
        }
        Ok(())
    }
}

#[mod_api::horizon_mod]
impl Hooks for Mod {
    fn register_render_pipelines(
        &self,
        _: &RegistrationContext,
        event: &mut mod_api::RegisterRenderPipelinesEvent<'_>,
    ) {
        for sprite in DANMAKU_SPRITES.into_iter().chain(bugs::SPRITES).chain([orbs::SPRITE]) {
            let texture = mod_api::Identifier::parse(sprite).unwrap();
            event.pipelines.push(
                mod_api::RenderPipeline::new(
                    pipeline_name(sprite),
                    mod_api::Identifier::parse("thkaguyamod_native:danmaku").unwrap(),
                    mod_api::PipelineBlend::Translucent,
                    mod_api::WorldDepth::Tested,
                )
                .textured(mod_api::PipelineTexture::Sprite(texture)),
            );
        }
    }

    fn standalone_models(&self, _: &RegistrationContext, event: &mut mod_api::StandaloneModelsEvent<'_>) {
        event.models.extend(props::models().map(str::to_owned));
    }

    fn model_baking_completed(&self, host: &mut dyn ClientHost, _: &mut mod_api::ModelBakingCompletedEvent) {
        props::baked(host);
    }

    fn add_section_geometry(&self, _: &RegistrationContext, event: &mut mod_api::AddSectionGeometryEvent<'_>) {
        event.renderers.register(std::sync::Arc::new(nue::Illusion));
    }

    fn register(&self, r: &mut dyn Registrar, cx: &RegistrationContext) {
        r.payload_handlers()
            .registrar("1")
            .optional()
            .play_to_client(mod_api::PayloadId(eye::WEARERS_PAYLOAD.into()), Some(std::sync::Arc::new(EyeWearers)))
            .play_to_client(mod_api::PayloadId(scan::PAYLOAD.into()), Some(std::sync::Arc::new(EyeScan)))
            .play_to_client(mod_api::PayloadId(seija::PAYLOAD.into()), Some(std::sync::Arc::new(TurnedOver)))
            .play_to_client(mod_api::PayloadId(nue::PAYLOAD.into()), Some(std::sync::Arc::new(FooledEyes)))
            .play_to_client(mod_api::PayloadId(props::PAYLOAD.into()), Some(std::sync::Arc::new(Props)))
            .play_to_client(mod_api::PayloadId(bugs::PAYLOAD.into()), Some(std::sync::Arc::new(Swarms)))
            .play_to_client(mod_api::PayloadId(dive::PAYLOAD.into()), Some(std::sync::Arc::new(Dive)))
            .play_to_client(mod_api::PayloadId(dive::SWIMMERS.into()), Some(std::sync::Arc::new(Swimmers)))
            .play_to_client(mod_api::PayloadId(chen::MAY.into()), Some(std::sync::Arc::new(ChenMay)))
            .play_to_client(mod_api::PayloadId(scope::SIGHT.into()), Some(std::sync::Arc::new(Sight)))
            .play_to_server(mod_api::PayloadId(scope::SCOPE.into()), std::sync::Arc::new(Scoping))
            .play_to_server(mod_api::PayloadId(chen::CLICK.into()), std::sync::Arc::new(ChenClick));
        let unseen = r.block_key("minecraft:structure_void");
        r.block_part(unseen, nue::Unseen);
        let glow = r.block_key(glow::BLOCK);
        r.block_part(glow, glow::Fades);
        combo::register(r);
        meiling::register(r);
        props::register(r);
        yuyuko::register(r);
        for &id in sdk::ITEMS {
            let key = r.item_key(id);
            r.item_part(key, TouhouItem);
        }
        r.item_part_tag(moved::TAG, TouhouItem);
        let torch = r
            .block_entity_type("gigatorch")
            .blocks(&[torch::GIGATORCH])
            .build();
        if let Err(error) = r.block_entity_part(&torch, TorchPart) {
            cx.refuse(&format!("cannot attach Giga Torch behavior: {error:?}"));
        }
    }

    fn living_entity_use_item_finish(
        &self,
        host: HostSide<'_>,
        event: &mut LivingEntityUseItemFinishEvent<'_>,
    ) {
        let HostSide::Server(host) = host else { return };
        if let Some(p) = event
            .entity
            .and_then(|id| host.casters().into_iter().find(|p| p.entity_id == id))
        {
            let item = event.stack.item().id(host);
            items::eaten(host, &item, p.uuid);
        }
    }

    fn level_tick_post(&self, host: HostSide<'_>, event: &mut LevelTickPostEvent) {
        let HostSide::Server(host) = host else { return };
        let dimension = event.level.dimension_id();
        items::tick(host, dimension);
        let batch = match SERVER.lock() {
            Ok(mut server) => server.tick(host, dimension),
            Err(_) => return,
        };
        if batch.fired.is_empty() && batch.gone.is_empty() {
            return;
        }
        let messages = batch.encode(30_000);
        for p in host.casters() {
            if p.dimension != dimension {
                continue;
            }
            for m in &messages {
                if let Some(player) = host.player(p.uuid) {
                    send_shots(host, player, m);
                }
            }
        }
    }

    fn client_packet(&self, _: &mut dyn ClientHost, event: &mut ClientPacketEvent<'_>) {
        let Some(payload) = &event.packet.custom_payload else {
            return;
        };
        if payload.channel != CHANNEL {
            return;
        }
        let batch = Batch::decode(&payload.data);
        if let Ok(mut shots) = CLIENT.lock() {
            for id in batch.gone {
                shots.remove(&id);
            }
            for mut s in batch.fired {
                if let Some(old) = shots.get(&s.id) {
                    s.prev = old.pos;
                }
                shots.insert(s.id, s);
            }
        }
    }

    fn interaction_key_mapping_triggered(&self, host: &mut dyn ClientHost, event: &mut mod_api::InteractionKeyMappingTriggeredEvent) -> Flow {
        if !event.cancelled {
            chen::clicked(host, event);
            if scope::clicked(host, event) {
                return Flow::Cancel;
            }
        }
        Flow::Continue
    }

    /// Reisen's scope comes before the Zoom mod.
    #[listener(priority = 1000)]
    fn zoom(&self, host: &dyn ClientHost, _: &mut mod_api::ZoomEvent) -> Option<mod_api::Zoom> {
        scope::zoom(host)
    }

    fn compute_fov(&self, host: &dyn ClientHost, event: &mut mod_api::ComputeFovEvent) {
        event.degrees = scope::view(host, event.degrees);
    }

    fn gui_layer_pre(&self, host: &dyn ClientHost, event: &mut mod_api::GuiLayerPreEvent<'_>) -> Flow {
        if scope::hides(host, event.layer) { Flow::Cancel } else { Flow::Continue }
    }

    fn render_gui_post(&self, host: &dyn ClientHost, event: &mut mod_api::RenderGuiPostEvent<'_>) {
        scope::draw(host, &mut *event.draw);
    }

    /// Seija turned over has her eyes where her head is.
    fn entity_size(&self, host: &dyn mod_api::Host, event: &mut mod_api::EntitySizeEvent<'_>) {
        seija::size(host, event);
    }

    /// And her left is her left, the way she sees it.
    fn movement_input(&self, _: &dyn ClientHost, event: &mut mod_api::MovementInputEvent) {
        if seija::flipped() {
            event.strafe = -event.strafe;
            std::mem::swap(&mut event.left_key, &mut event.right_key);
        }
    }

    fn client_tick_post(&self, host: &mut dyn ClientHost, _event: &mut ClientTickPostEvent) {
        nue::client_tick(host);
        props::client_tick(host);
        bugs::client_tick(host);
        dive::client_tick(host);
        seija::client_tick(host);
        scan::client_tick(host);
        scope::client_tick(host);
        orbs::client_tick(host);
        if let Ok(mut shots) = CLIENT.lock() {
            shots.retain(|_, s| s.step());
        }
    }

    fn client_level_unload(
        &self,
        _host: &mut dyn ClientHost,
        _event: &mut ClientLevelUnloadEvent<'_>,
    ) {
        nue::clear();
        props::clear();
        bugs::clear();
        chen::client_clear();
        scope::client_clear();
        dive::client_clear();
        seija::client_clear();
        scan::clear();
        orbs::client_clear();
        if let Ok(mut shots) = CLIENT.lock() {
            shots.clear();
        }
    }

    fn submit_custom_geometry(
        &self,
        host: &dyn ClientHost,
        event: &mut SubmitCustomGeometryEvent<'_>,
    ) {
        props::draw(host, event.draw, event.view.partial_tick);
        scan::draw(host, event.draw, event.view.partial_tick);
        let ghosts = props::ghosts(event.view.partial_tick);
        let Ok(shots) = CLIENT.lock() else { return };
        if shots.is_empty() && ghosts.is_empty() && !bugs::any() && !orbs::any() {
            return;
        }
        let Some(camera) = host.camera() else { return };
        let yaw = f64::from(camera.yaw).to_radians();
        let forward = angle(camera.yaw, camera.pitch);
        let right = v3(-yaw.cos(), 0.0, -yaw.sin());
        let up = v3(
            right.y * forward.z - right.z * forward.y,
            right.z * forward.x - right.x * forward.z,
            right.x * forward.y - right.y * forward.x,
        );
        for (at, way) in ghosts {
            draw_ghost(host, event.draw, at, way, right, up);
        }
        let mut knives = Vec::new();
        let mut swarm = bugs::Batch::new();
        bugs::draw(host, &mut swarm, event.view.partial_tick, right, up);
        orbs::draw(host, &mut swarm, event.view.partial_tick);
        for s in shots.values() {
            if let Some(kind) = form::bug(s.form, s.color) && s.count >= 0 {
                let at = s.prev.lerp(s.pos, f64::from(event.view.partial_tick));
                let time = f64::from(s.count) + f64::from(event.view.partial_tick) + f64::from(s.id % 64);
                bugs::one(&mut swarm, kind, at, s.motion, time, bugs::shade(host, at).max(0.6), right, up);
                continue;
            }
            if s.form == form::ORB && s.count >= 0 {
                let at = s.prev.lerp(s.pos, f64::from(event.view.partial_tick));
                let time = f64::from(s.count) + f64::from(event.view.partial_tick);
                orbs::one(&mut swarm, at, time * 0.5, f64::from(s.size), bugs::shade(host, at).max(0.6));
                continue;
            }
            if s.form == form::SILVER && s.count >= 0 {
                knives.push((s.prev.lerp(s.pos, f64::from(event.view.partial_tick)), s.angle));
                continue;
            }
            if s.laser == laser::NONE {
                if s.form == form::NEEDLE && s.count >= 0 {
                    let mut thin = s.clone();
                    let half = rt::jnorm(s.angle) * 0.5;
                    (thin.prev, thin.pos, thin.length) = (s.prev - half, s.pos - half, 1.0);
                    (thin.size, thin.form) = (0.06, 0);
                    draw_laser(host, event.draw, event.view.partial_tick, &thin, forward);
                    continue;
                }
                draw_shot(host, event.draw, event.view.partial_tick, s, right, up);
            } else {
                draw_laser(host, event.draw, event.view.partial_tick, s, forward);
            }
        }
        bugs::flush(host, event.draw, swarm);
        props::draw_knives(host, event.draw, &knives);
    }

    // ---- The Giga Torch (torch.rs) ----

    fn block_changed(&self, host: &dyn mod_api::LevelHost, event: &mut mod_api::BlockChangedEvent) {
        torch::block_changed(host, event);
    }

    fn server_tick(&self, host: &mut dyn ServerHost, event: &mut ServerTickEvent<'_>) {
        eye::tick(host);
        torch::server_tick(host, event);
        combo::server_tick(host);
        seiga::tick(host);
        cirno::tick(host);
        signature::tick(host);
        if matches!(event.phase, mod_api::ServerTickPhase::ServerTickEnd { world_running: true }) {
            junko::tick(host);
            seija::tick(host);
            nue::tick(host);
            sakuya::tick(host);
            meiling::tick(host);
            let mut drawn = Vec::new();
            murasa::tick(host, &mut drawn);
            yuyuko::tick(host, &mut drawn);
            wrench::tick(host, &mut drawn);
            turret::tick(host, &mut drawn);
            youmu::tick(host, &mut drawn);
            yoshika::tick(host);
            wriggle::tick(host);
            chen::tick(host);
            scope::tick(host);
            ran::tick(host);
            scan::tick(host);
            orbs::tick(host, &mut drawn);
            company::tick(host);
            nitori::tick(host);
            spark::tick(host);
            dive::tick(host);
            suwako::tick(host, &mut drawn);
            tenshi::tick(host, &mut drawn);
            iku::tick(host, &mut drawn);
            joon::tick(host);
            charge::tick(host);
            props::tell(host, &drawn);
        }
        study::tick(host);
        tome::tick(host);
    }

    /// A zombie Seiga's talismans struck dies: it gets up as her jiang shi (`seiga`).
    fn living_death(&self, host: &mut dyn ServerHost, event: &mut mod_api::LivingDeathEvent<'_>) -> Flow {
        if seiga::is_zombie(event.kind) {
            seiga::died(host, event.entity, event.kind);
        }
        yoshika::died(host, event.entity);
        wriggle::fell(host, event.source.causing, event.entity);
        Flow::Continue
    }

    /// Experience goes into Junko's card before it goes to her, as it does with Mending.
    fn player_xp_change(&self, host: &mut dyn ServerHost, event: &mut mod_api::PlayerXpChangeEvent<'_>) -> Flow {
        if event.amount > 0 {
            event.amount = junko::recharge(host, event.player, event.amount);
        }
        Flow::Continue
    }

    /// The Mochi Hammer's combo (`combo`): its first hit leaves no invulnerability, so a second
    /// lands while the mob is in the air; any other hammer hit within the first's 10 ticks is held off.
    fn living_incoming_damage(&self, _: &mut dyn LevelRandomHost, event: &mut LivingIncomingDamageEvent<'_>) -> Flow {
        if turret::spared(event.entity as u32, event.source.causing) || seiga::spared(event.entity as u32, event.source.causing as u32) || sakuya::holds(event.source.causing) || sakuya::holds(event.source.direct) {
            return Flow::Cancel;
        }
        // What Arcadian danmaku a parry was too late to turn does nothing either.
        if event.source.damage_type.starts_with("arcadiandream:danmaku") && youmu::parries(event.entity as u32) {
            return Flow::Cancel;
        }
        // Youmu shrugs off the first hits mobs land.
        if youmu::voids(event.entity as u32, event.source.causing, event.source.damage_type, event.container.new_damage()) {
            return Flow::Cancel;
        }
        if combo::is_hammer(event.weapon) && event.source.causing != 0 && event.source.direct == event.source.causing {
            match combo::hit(event.entity) {
                combo::Hit::First => event.container.set_post_attack_invulnerability_ticks(0),
                combo::Hit::Second => {}
                combo::Hit::Held => return Flow::Cancel,
            }
        }
        if EACH.load(std::sync::atomic::Ordering::Relaxed) {
            event.container.set_post_attack_invulnerability_ticks(0);
        }
        meiling::punched(event);
        let amount = event.container.new_damage();
        let amount = seija::harm(event.entity as u32, event.source.damage_type, amount);
        let amount = murasa::braced(event.entity as u32, amount);
        // Danmaku of other mods that Junko fires, as `card_power` does for ours.
        let causing = event.source.causing;
        let fired = causing != 0 && event.source.direct != causing && event.source.direct != 0;
        let amount = if fired && !matches!(event.source.damage_type.as_ref(), "minecraft:thrown" | "minecraft:arrow" | "minecraft:trident" | "minecraft:indirect_magic") {
            amount * junko::holding(causing as u32)
        } else {
            amount
        };
        // Wriggle's bugs stop what they can of it.
        let left = wriggle::guarded(event.entity as u32, event.source.causing, event.source.damage_type, amount);
        if left <= 0.0 && amount > 0.0 {
            return Flow::Cancel;
        }
        event.container.set_new_damage(left);
        if left > 0.0 && causing != 0 && causing != event.entity {
            junko::struck(event.entity as u32);
            orbs::struck(event.entity as u32);
        }
        wriggle::struck(event.source.causing, event.entity as u32, left);
        Flow::Continue
    }

    /// A Closed 3rd Eye's wearer has no name tag (`eye`).
    fn render_name_tag(&self, _: &dyn ClientHost, event: &mut mod_api::RenderNameTagEvent<'_>) {
        // What is turned over goes by another name while it is drawn.
        if eye::untagged(event.entity_id) || seija::over(event.entity_id) {
            event.visible = false;
        }
    }

    fn server_stopped(&self, _: &mut dyn ServerHost, _: &mut mod_api::ServerStoppedEvent) {
        eye::forget();
        seija::forget();
        nue::forget();
        sakuya::forget();
        meiling::forget();
        study::forget();
        murasa::forget();
        yuyuko::forget();
        wrench::forget();
        turret::forget();
        youmu::forget();
        yoshika::forget();
        wriggle::forget();
        glow::forget();
        chen::forget();
        scope::forget();
        ran::forget();
        scan::forget();
        orbs::forget();
        company::forget();
        spark::forget();
        dive::forget();
        suwako::forget();
        tenshi::forget();
        iku::forget();
        joon::forget();
        charge::forget();
        props::forget();
        torch::clear();
    }

    fn potential_spawns(&self, host: &dyn Host, event: &mut PotentialSpawnsEvent<'_>) -> Flow {
        torch::potential_spawns(host, event);
        Flow::Continue
    }

    fn entity_join_level(
        &self,
        host: &mut dyn ServerHost,
        event: &mut EntityJoinLevelEvent<'_>,
    ) -> Flow {
        // Sakuya's bundle is never on the ground: whoever has it is given it anew, so one picked up is a copy.
        if event.kind == "minecraft:item" && sakuya::is_bundle(host, event.entity as u32) {
            return Flow::Cancel;
        }
        if event.loaded_from_disk && event.kind == "minecraft:mannequin" && turret::left_over(host, event.entity as u32) {
            return Flow::Cancel;
        }
        sakuya::joined(host, event.entity as u32);
        yoshika::joined(host, event.entity as u32);
        torch::entity_join_level(host, event)
    }

    /// Nor is it ever picked up, wherever one may still lie.
    fn item_picked_up(&self, host: &mut dyn ServerHost, event: &mut mod_api::ItemPickedUpEvent<'_>) {
        let bundle = event.item.stack(host).is_some_and(|s| moved::id(host, &s) == sakuya::KNIVES);
        if bundle {
            *event.can_pickup = mod_api::TriState::False;
        }
    }

    fn village_siege(&self, host: &mut dyn ServerHost, event: &mut VillageSiegeEvent<'_>) -> Flow {
        torch::village_siege(host, event)
    }

    /// A bomb in Marisa's hands (`spark`); it goes on to do what it does.
    fn right_click_item(&self, host: HostSide<'_>, event: &mut mod_api::RightClickItemEvent<'_>) -> Flow {
        if let HostSide::Server(host) = host {
            spark::used(host, event.click.stack);
        }
        Flow::Continue
    }

    /// Seiga's and Yoshika's friends leave players, dolls and each other alone.
    fn living_change_target(&self, host: &dyn Host, event: &mut mod_api::LivingChangeTargetEvent<'_>) -> Flow {
        let Some(target) = event.new_target.map(|t| t.entity()) else { return Flow::Continue };
        let kind = target.kind(host).map(|k| k.id(host)).unwrap_or_default();
        if seiga::leaves(event.mob.entity().id(), target.id(), &kind) { Flow::Cancel } else { Flow::Continue }
    }

    fn right_click_block(&self, host: HostSide<'_>, event: &mut RightClickBlockEvent<'_>) -> Flow {
        if let HostSide::Server(host) = host {
            if rope::right_click_block(host, event) {
                *event.cancellation_result = mod_api::InteractionResult::SuccessServer;
                return Flow::Cancel;
            }
            torch::right_click_block(host, event);
        }
        Flow::Continue
    }
}

struct TorchPart;
impl BlockPart for TorchPart {
    fn block_subscribed(&self) -> &'static [Option<HookId>] {
        &[]
    }
}
impl BlockEntityPart for TorchPart {
    fn block_entity_subscribed(&self) -> &'static [Option<HookId>] {
        &[
            Some(HookId::BlockEntityTicks),
            Some(HookId::BlockEntityTick),
        ]
    }
    fn block_entity_ticks(&self, _: &dyn Host, event: &mut BlockEntityTicksEvent<'_>) {
        event.ticks = true;
    }
    fn block_entity_tick(&self, host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent<'_>) {
        torch::block_entity_tick(host, event);
    }
}

fn send_shots(host: &mut dyn ServerHost, player: mod_api::PlayerRef, message: &[u8]) {
    let mut body = Vec::with_capacity(1 + CHANNEL.len() + message.len());
    body.push(CHANNEL.len() as u8);
    body.extend(CHANNEL.as_bytes());
    body.extend(message);
    let packet = mod_api::Identifier::parse("minecraft:custom_payload").unwrap();
    let _ = host.player_send_packet(player, mod_api::ClientboundPlayPacket::new(packet, body));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn experience_adds_up_as_vanilla_counts_it() {
        assert_eq!(total_xp(0, 0.0), 0);
        assert_eq!(total_xp(16, 0.0), 352);
        assert_eq!(total_xp(30, 0.0), 1395);
        assert_eq!(total_xp(1, 0.5), 7 + 4);
    }

    #[test]
    fn a_ray_finds_the_box_in_its_way() {
        let b = [[-0.5, 0.0, 4.0], [0.5, 2.0, 5.0]];
        assert!(
            (ray_box(v3(0.0, 1.0, 0.0), v3(0.0, 0.0, 1.0), 32.0, b).unwrap() - 4.0).abs() < 1e-9
        );
        assert!(ray_box(v3(0.0, 1.0, 0.0), v3(1.0, 0.0, 0.0), 32.0, b).is_none());
        assert!(ray_box(v3(0.0, 1.0, 0.0), v3(0.0, 0.0, 1.0), 3.0, b).is_none());
    }

    #[test]
    fn soft_blocks_let_shots_through() {
        for b in [
            "minecraft:air",
            "minecraft:cave_air",
            "minecraft:water",
            "minecraft:short_grass",
            "minecraft:torch",
            "minecraft:poppy",
        ] {
            assert!(passable(b), "{b}");
        }
        for b in [
            "minecraft:stone",
            "minecraft:oak_planks",
            "minecraft:grass_block",
            "minecraft:glass",
        ] {
            assert!(!passable(b), "{b}");
        }
    }

    #[test]
    fn animals_are_told_apart() {
        assert!(passive("minecraft:cow"));
        assert!(passive("minecraft:villager"));
        assert!(!passive("minecraft:zombie"));
        assert!(!passive("minecraft:player"));
    }
}
