//! Fairies as friends, those of this mod and Arcadian Dream's alike. A flower may win one over, as a
//! bone does a wolf. A player who is a fairy can just offer it, and has better luck; anyone else
//! first catches her in a Fairy Jar (Kappa Tech's), gives each in it a Pacifier and lets them out.
//! Both only in the Overworld and the Nether. A friend is as a dog: she follows, stays when told to, comes back to
//! an owner who got far, and fights what fights them. Told to stay (or with her owner away) near a
//! doll anchor, she patrols round it: Alice Dolls says where it is, with a tag.

use std::collections::{HashMap, HashSet};
use std::sync::{LazyLock, Mutex, OnceLock};

use mod_api::{
    EntityInteractEvent, EntityRef, Hand, Host, HostSide, HostTransaction, InteractionResult, ItemPlace, ItemResource, ItemStack, LevelRef,
    ParticleKey, ParticleOptions, PlayerRef, Registrar, ServerHost, SoundSource, Text,
};

use crate::ai::flight::safe_velocity;
use crate::pattern::rotate_default;
use crate::shot::{Shot, form, shot_full};
use crate::vec::{Rng, V3, angle_to, v3, yaw_of};

const JARS: [&str; 2] = ["kappa_tech:fairy_jar", "kappa_tech:jar_of_fairy"];
const FLOWERS: &str = "minecraft:flowers";
/// On a fairy who is calm: pacified, or someone's friend. Arcadian Dream leaves hers alone by it.
pub const TAME_TAG: &str = "thmobs.tame";
/// And whose, by uuid, and whether she was told to stay.
const FRIEND_TAG: &str = "thmobs.friend.";
const STAYS_TAG: &str = "thmobs.stays";
/// From Alice Dolls, every two seconds: the doll anchor near her, as `<x>.<y>.<z>`.
const ANCHOR_TAG: &str = "alice_dolls.anchor.";
const ANCHOR_RANGE: f64 = 20.0;
const ANCHOR_FORGOTTEN: u64 = 100;

/// Where she can be caught and befriended: not in Gensokyo.
const PLACES: [&str; 2] = ["minecraft:overworld", "minecraft:the_nether"];
const CHARACTERS: [&str; 3] = ["lunatic.character.Cirno", "lunatic.character.Daiyousei", "lunatic.character.Clownpiece"];
const ALL_TAG: &str = "lunatic.all_characters";
const FREE_TAG: &str = "lunatic.no_cost";

/// How likely a flower is to win one over: one in four, and two in three for a fairy.
const CHANCE: f32 = 1.0 / 4.0;
const FAIRY_CHANCE: f32 = 2.0 / 3.0;
const HEALS: f32 = 4.0;

/// Nearer her owner than this she hovers; farther than the other she is beside them at once.
const NEAR: f64 = 4.0;
const FAR: f64 = 16.0;
/// How far from who or what she keeps to she chases a foe, how long for without a shot, and how
/// far off she stays.
const CHASE: f64 = 24.0;
const PATIENCE: u64 = 200;
const STAND_OFF: f64 = 6.0;
const SHOT_EVERY: u64 = 30;
/// A mob's shot does two more: a dog's bite.
const SHOT_DAMAGE: f32 = 2.0;
/// Of the danmaku colours.
const AQUA: u8 = 5;
const WHITE: u8 = 7;

struct Friend {
    dimension: String,
    /// None: only pacified yet.
    owner: Option<u128>,
    stays: bool,
    anchor: Option<([i32; 3], u64)>,
    /// What she fights, and until when.
    foe: Option<(u32, u64)>,
    /// What her last shots were for: they hit nothing else.
    aimed: u32,
    shot_at: u64,
    /// Where she patrols to, and until when.
    way: Option<(V3, u64)>,
}

static FRIENDS: LazyLock<Mutex<HashMap<u32, Friend>>> = LazyLock::new(Default::default);
/// Those who left, whose shots may still fly.
static GONE: LazyLock<Mutex<HashSet<u32>>> = LazyLock::new(Default::default);
/// Fairies who just came into a level, to be looked at, and until when.
static NEW: Mutex<Vec<(u32, u64)>> = Mutex::new(Vec::new());
/// The entity ids of the friends' owners, as of the last tick.
static OWNERS: LazyLock<Mutex<HashMap<u32, u128>>> = LazyLock::new(Default::default);
/// Blows between an owner or a friend and something else: the victim and who did it.
static BLOWS: Mutex<Vec<(u32, u32)>> = Mutex::new(Vec::new());
static SHOTS: Mutex<Vec<(String, u32, Shot)>> = Mutex::new(Vec::new());
static RNG: LazyLock<Mutex<Rng>> = LazyLock::new(|| Mutex::new(Rng::new(0x00F1_0E45)));
static HEART: OnceLock<ParticleKey> = OnceLock::new();
static SMOKE: OnceLock<ParticleKey> = OnceLock::new();

pub fn register(r: &mut dyn Registrar) {
    let _ = HEART.set(r.particle_key("minecraft:heart"));
    let _ = SMOKE.set(r.particle_key("minecraft:smoke"));
}

/// A fairy of either mod.
pub fn is_fairy(kind: &str) -> bool {
    match kind.split_once(':') {
        Some(("thmobs" | "arcadiandream", name)) => name == "fairy" || name.ends_with("_fairy"),
        _ => false,
    }
}

pub fn joined(id: u32, kind: &str) {
    if is_fairy(kind)
        && let Ok(mut new) = NEW.lock()
    {
        new.push((id, crate::now() + 100));
    }
}

pub fn left(id: u32) {
    if FRIENDS.lock().is_ok_and(|mut f| f.remove(&id).is_some())
        && let Ok(mut gone) = GONE.lock()
    {
        gone.insert(id);
    }
}

pub fn clear() {
    FRIENDS.lock().map(|mut f| f.clear()).ok();
    GONE.lock().map(|mut f| f.clear()).ok();
    NEW.lock().map(|mut f| f.clear()).ok();
    OWNERS.lock().map(|mut f| f.clear()).ok();
    BLOWS.lock().map(|mut f| f.clear()).ok();
    SHOTS.lock().map(|mut f| f.clear()).ok();
}

pub fn tame(id: u32) -> bool {
    FRIENDS.lock().is_ok_and(|f| f.contains_key(&id))
}

/// Whether a shot of `owner`'s passes `id` by. A friend's hits only what it was fired at; everyone
/// else's passes the fairies, whom only a friend's may hit.
pub fn spares(owner: u32, id: u32) -> bool {
    if let Ok(friends) = FRIENDS.lock()
        && let Some(f) = friends.get(&owner)
    {
        return f.aimed != id;
    }
    GONE.lock().is_ok_and(|g| g.contains(&owner)) || crate::ai::ours(id)
}

/// Whether a friend is after `id`.
pub fn hunted(id: u32) -> bool {
    FRIENDS.lock().is_ok_and(|f| f.values().any(|f| f.aimed == id))
}

/// The friends' shots for `dimension`.
pub fn shots(dimension: &str) -> Vec<(u32, Shot)> {
    let Ok(mut all) = SHOTS.lock() else { return Vec::new() };
    let (here, rest): (Vec<_>, Vec<_>) = std::mem::take(&mut *all).into_iter().partition(|(d, _, _)| d == dimension);
    *all = rest;
    here.into_iter().map(|(_, id, s)| (id, s)).collect()
}

/// From every wound: kept if a friend or an owner is in it.
pub fn hurt(victim: i32, causing: i32) {
    let (Ok(victim), Ok(causing)) = (u32::try_from(victim), u32::try_from(causing)) else { return };
    if causing == 0 || victim == causing {
        return;
    }
    let owners = OWNERS.lock().is_ok_and(|o| o.contains_key(&victim) || o.contains_key(&causing));
    if (owners || tame(victim))
        && let Ok(mut blows) = BLOWS.lock()
        && blows.len() < 256
    {
        blows.push((victim, causing));
    }
}

/// What her tags say of her: whose she is and whether she stays. None: she is wild.
fn told(tags: &[String]) -> Option<(Option<u128>, bool)> {
    let has = |tag: &str| tags.iter().any(|t| t == tag);
    has(TAME_TAG).then(|| {
        let owner = tags.iter().find_map(|t| u128::from_str_radix(t.strip_prefix(FRIEND_TAG)?, 16).ok());
        (owner, has(STAYS_TAG))
    })
}

fn anchor_in(tag: &str) -> Option<[i32; 3]> {
    let mut parts = tag.strip_prefix(ANCHOR_TAG)?.split('.').map(|p| p.parse().ok());
    let at = [parts.next()??, parts.next()??, parts.next()??];
    parts.next().is_none().then_some(at)
}

fn roll() -> f32 {
    RNG.lock().map_or(1.0, |mut r| r.float())
}

fn puff(host: &mut dyn ServerHost, entity: EntityRef, heart: bool) {
    let key = if heart { HEART.get() } else { SMOKE.get() };
    if let (Some(&key), Some(level), Some([x, y, z])) = (key, entity.level(host), entity.position(host)) {
        level.send_particles(host, &ParticleOptions::simple(key), None, [x, y + 0.9, z], [0.3; 3], 0.02, 7);
    }
}

fn sound(host: &mut dyn ServerHost, entity: EntityRef, id: &str, pitch: f32) {
    if let (Some(level), Some(at)) = (entity.level(host), entity.position(host)) {
        level.play_sound(host, id, at, SoundSource::Neutral, 0.8, pitch);
    }
}

fn say(host: &mut dyn ServerHost, player: PlayerRef, text: &str) {
    let _ = player.action_bar(host, Text::literal(text));
}

fn tagged(host: &dyn Host, player: PlayerRef, any: &[&str]) -> bool {
    player.entity().tags(host).unwrap_or_default().iter().any(|t| any.contains(&t.as_str()))
}

fn free(host: &dyn Host, player: PlayerRef) -> bool {
    player.has_infinite_materials(host) == Some(true) || tagged(host, player, &[FREE_TAG])
}

fn a_fairy(host: &dyn Host, player: PlayerRef) -> bool {
    tagged(host, player, &[CHARACTERS[0], CHARACTERS[1], CHARACTERS[2], ALL_TAG])
}

pub fn is_jar(host: &dyn Host, stack: &ItemStack) -> bool {
    JARS.contains(&stack.item().id(host).as_str())
}

fn is_flower(host: &dyn Host, stack: &ItemStack) -> bool {
    mod_api::Identifier::parse(FLOWERS)
        .ok()
        .and_then(|id| host.tags().key(&id))
        .and_then(|tag| host.tags().is_in_tag(stack.item(), tag))
        == Some(true)
}

fn take_one(host: &mut dyn ServerHost, place: &ItemPlace, stack: &ItemStack) -> bool {
    let resource = ItemResource::of(stack);
    host.transaction(|host, tx| (place.extract(host, tx, &resource, 1) == 1).then_some(()).ok_or(())).is_ok()
}

/// A click on a fairy, `kind` of hers: None when it is nothing of this.
pub fn interact(host: HostSide<'_>, event: &EntityInteractEvent<'_>) -> Option<InteractionResult> {
    let uses = |host: &dyn Host| {
        event.stack.map(|s| if is_jar(host, s) { 1 } else if is_flower(host, s) { 2 } else { 3 }).unwrap_or(0)
    };
    let host = match host {
        HostSide::Server(host) => host,
        HostSide::Client(host) => return matches!(uses(host), 1 | 2).then_some(InteractionResult::Success),
    };
    let uses = uses(host);
    // A jar's click is Kappa Tech's.
    if matches!(uses, 1 | 3) || uses == 0 && event.hand != Hand::Main {
        return None;
    }
    let player = host.players().acting_player()?;
    let entity = host.entity(u32::try_from(event.entity).ok()?)?;
    if !host.living(entity)?.health(host).is_some_and(|hp| hp > 0.0) {
        return None;
    }
    let tags = entity.tags(host).unwrap_or_default();
    let calm = told(&tags);
    let owner = calm.and_then(|c| c.0);
    match (uses, event.stack) {
        (0, _) => {
            if owner != Some(player.uuid()) {
                return None;
            }
            let stays = !calm.is_some_and(|c| c.1);
            if stays { entity.add_tag(host, STAYS_TAG) } else { entity.remove_tag(host, STAYS_TAG) };
            if let Ok(mut f) = FRIENDS.lock()
                && let Some(f) = f.get_mut(&entity.id())
            {
                (f.stays, f.foe) = (stays, None);
            }
            say(host, player, if stays { "She stays here" } else { "She follows you" });
        }
        (_, Some(stack)) => befriend(host, player, event, entity, stack, calm),
        _ => return None,
    }
    Some(InteractionResult::Success)
}

fn befriend(
    host: &mut dyn ServerHost,
    player: PlayerRef,
    event: &EntityInteractEvent<'_>,
    entity: EntityRef,
    flower: &ItemStack,
    calm: Option<(Option<u128>, bool)>,
) {
    let place = ItemPlace::PlayerHand { player: player.uuid(), hand: event.hand };
    if let Some((Some(owner), _)) = calm {
        let Some(living) = host.living(entity).filter(|_| owner == player.uuid()) else {
            return say(host, player, "She is someone else's friend");
        };
        if living.health(host) < living.max_health(host) && (free(host, player) || take_one(host, &place, flower)) {
            living.heal(host, HEALS);
            puff(host, entity, true);
        }
        return;
    }
    if !PLACES.contains(&event.dimension) {
        return say(host, player, "Fairies only make friends in the Overworld and the Nether");
    }
    let fairy = a_fairy(host, player);
    if calm.is_none() && !fairy {
        return say(host, player, "She is too wild: catch her in a Fairy Jar and give her a Pacifier first");
    }
    if !free(host, player) && !take_one(host, &place, flower) {
        return;
    }
    if roll() >= if fairy { FAIRY_CHANCE } else { CHANCE } {
        puff(host, entity, false);
        return say(host, player, "She likes the flower, but not you yet");
    }
    for tag in entity.tags(host).unwrap_or_default() {
        if tag.starts_with(crate::ai::PACK_TAG) {
            entity.remove_tag(host, &tag);
        }
    }
    entity.add_tag(host, TAME_TAG);
    entity.add_tag(host, &format!("{FRIEND_TAG}{:x}", player.uuid()));
    if let Some(mob) = host.mob(entity) {
        mob.set_persistence_required(host);
        mob.set_target(host, None);
    }
    know(entity.id(), event.dimension, Some(player.uuid()), false);
    puff(host, entity, true);
    sound(host, entity, "minecraft:entity.allay.item_given", 1.3);
    say(host, player, "She is your friend now! An empty hand tells her to stay or follow");
}

fn know(id: u32, dimension: &str, owner: Option<u128>, stays: bool) {
    if let Ok(mut friends) = FRIENDS.lock() {
        friends.insert(id, Friend {
            dimension: dimension.to_owned(),
            owner,
            stays,
            anchor: None,
            foe: None,
            aimed: 0,
            shot_at: 0,
            way: None,
        });
    }
}

// ---- What friends do ----

fn air(host: &dyn Host, level: LevelRef, at: V3) -> bool {
    [0, 1].into_iter().all(|up| {
        crate::block_id(host, level, [at.x.floor() as i32, at.y.floor() as i32 + up, at.z.floor() as i32]).is_some_and(|b| b.ends_with("air"))
    })
}

/// Towards `to`, easing in, at most `most` a tick.
fn towards(at: V3, now: V3, to: V3, most: f64) -> V3 {
    let way = to - at;
    let length = way.length();
    let wanted = if length < 0.05 { V3::ZERO } else { way * ((length * 0.15).min(most) / length) };
    now * 0.6 + wanted * 0.4
}

/// A place to patrol to round the anchor at `anchor`: four to twelve blocks off, above its foot.
fn way_round(anchor: [i32; 3], rng: &mut Rng) -> V3 {
    let turn = f64::from(rng.float()) * std::f64::consts::TAU;
    let out = 4.0 + f64::from(rng.float()) * 8.0;
    let middle = V3::from_array(anchor.map(|v| f64::from(v) + 0.5));
    middle + v3(turn.cos() * out, 0.5 + f64::from(rng.float()) * 3.0, turn.sin() * out)
}

/// Whether a friend may be set on `id`: a living thing, but no player, no doll, nobody's pet and no
/// other friend.
fn fair_game(host: &mut dyn ServerHost, id: u32) -> bool {
    let Some(entity) = host.entity(id).filter(|_| !tame(id)) else { return false };
    if !host.living(entity).and_then(|l| l.health(host)).is_some_and(|hp| hp > 0.0) {
        return false;
    }
    let Some(kind) = entity.kind(host).map(|k| k.id(host)) else { return false };
    if matches!(kind.as_str(), "minecraft:player" | "minecraft:armor_stand" | "minecraft:mannequin") || kind.starts_with("alice_dolls:") {
        return false;
    }
    !entity.nbt(host).is_some_and(|nbt| nbt.contains_key(&"Owner".into()))
}

fn take_blows(host: &mut dyn ServerHost) {
    let blows = BLOWS.lock().map(|mut b| std::mem::take(&mut *b)).unwrap_or_default();
    for (victim, causing) in blows {
        let owner_of = |id: u32| OWNERS.lock().ok().and_then(|o| o.get(&id).copied());
        let whose = FRIENDS.lock().ok().and_then(|f| f.get(&victim).map(|f| f.owner));
        // One only pacified turns wild again when a player hurts her.
        if whose == Some(None) && host.entity(causing).and_then(|e| e.kind(host)).is_some_and(|k| k.id(host) == "minecraft:player") {
            if let Some(entity) = host.entity(victim) {
                entity.remove_tag(host, TAME_TAG);
            }
            if let Ok(mut f) = FRIENDS.lock() {
                f.remove(&victim);
            }
            continue;
        }
        let (side, foe) = match (whose, owner_of(victim), owner_of(causing)) {
            (Some(Some(owner)), _, by) if by != Some(owner) => (owner, causing),
            (None, Some(owner), _) => (owner, causing),
            (None, None, Some(owner)) => (owner, victim),
            _ => continue,
        };
        if !fair_game(host, foe) {
            continue;
        }
        let until = crate::now() + PATIENCE;
        if let Ok(mut friends) = FRIENDS.lock() {
            for (id, f) in friends.iter_mut() {
                // Her own quarrels are hers; her owner's are all their friends'.
                if f.owner == Some(side) && (whose.is_none() || *id == victim) {
                    f.foe = Some((foe, until));
                }
            }
        }
    }
}

/// Every level tick, before the wild ones are moved.
pub fn tick(host: &mut dyn ServerHost, level: LevelRef) {
    let now = crate::now();
    let dimension = level.dimension_id().to_owned();
    let new = NEW.lock().map(|mut n| std::mem::take(&mut *n)).unwrap_or_default();
    for (id, until) in new {
        let Some(entity) = host.entity(id) else { continue };
        if entity.level(host) != Some(level) {
            if now < until
                && let Ok(mut n) = NEW.lock()
            {
                n.push((id, until));
            }
            continue;
        }
        if !tame(id)
            && let Some((owner, stays)) = told(&entity.tags(host).unwrap_or_default())
        {
            know(id, &dimension, owner, stays);
        }
    }
    let ids: Vec<u32> = FRIENDS.lock().map(|f| f.iter().filter(|(_, f)| f.dimension == dimension).map(|(id, _)| *id).collect()).unwrap_or_default();
    if ids.is_empty() {
        return;
    }
    take_blows(host);
    for id in ids {
        if step(host, level, id, now).is_none()
            && host.entity(id).is_none()
        {
            left(id);
        }
    }
}

/// One tick of one of them.
fn step(host: &mut dyn ServerHost, level: LevelRef, id: u32, now: u64) -> Option<()> {
    let entity = host.entity(id)?;
    let living = host.living(entity)?;
    let mob = host.mob(entity)?;
    if living.health(host)? <= 0.0 || mob.ai_paused(host) == Some(true) {
        return Some(());
    }
    let at = V3::from_array(entity.position(host)?);
    let motion = V3::from_array(entity.velocity(host)?);
    if (now + u64::from(id)) % 20 == 0 {
        for tag in entity.tags(host).unwrap_or_default() {
            if tag.starts_with(ANCHOR_TAG) {
                entity.remove_tag(host, &tag);
                if let Some(p) = anchor_in(&tag)
                    && let Ok(mut f) = FRIENDS.lock()
                    && let Some(f) = f.get_mut(&id)
                {
                    f.anchor = Some((p, now + ANCHOR_FORGOTTEN));
                }
            }
        }
    }
    let (owner, stays, anchor, mut foe, shot_at, mut way) =
        FRIENDS.lock().ok()?.get(&id).map(|f| (f.owner, f.stays, f.anchor, f.foe, f.shot_at, f.way))?;
    let with = owner.and_then(|o| host.player(o)).filter(|p| {
        p.level(host) == Some(level) && host.living(p.entity()).and_then(|l| l.health(host)).is_some_and(|hp| hp > 0.0)
    });
    if let (Some(owner), Some(p)) = (owner, with)
        && let Ok(mut o) = OWNERS.lock()
    {
        o.insert(p.entity().id(), owner);
    }
    let beside = with.and_then(|p| p.entity().position(host)).map(V3::from_array);
    let middle = |p: [i32; 3]| V3::from_array(p.map(|v| f64::from(v) + 0.5));
    let anchor = anchor.filter(|(p, until)| now < *until && (middle(*p) - at).length() <= ANCHOR_RANGE + 4.0).map(|(p, _)| p);
    let patrols = owner.is_some() && anchor.is_some() && (stays || beside.is_none());

    // What she keeps to, and so how far she chases.
    let home = if patrols { anchor.map(middle) } else if stays { None } else { beside };
    let prey = foe.filter(|(_, until)| now < *until).zip(home).and_then(|((id, _), home)| {
        let e = host.entity(id)?;
        let b = crate::bounds(host, e)?;
        let to = (V3::from_array(b[0]) + V3::from_array(b[1])) * 0.5;
        let alive = host.living(e)?.health(host)? > 0.0;
        (alive && e.level(host) == Some(level) && (to - home).length() <= CHASE).then_some((id, to))
    });
    if prey.is_none() {
        foe = None;
    }

    let mut look = None;
    let mut fired = None;
    let velocity = if let Some((prey, to)) = prey {
        let off = at - to;
        let flat = v3(off.x, 0.0, off.z);
        let out = if flat.length() > 0.1 { flat.normalize() } else { v3(1.0, 0.0, 0.0) };
        look = Some(to - at);
        let eye = at + v3(0.0, entity.eye_height(host).unwrap_or(1.2), 0.0);
        if now >= shot_at + SHOT_EVERY && off.length() <= FAR && level.line_of_sight(host, eye.array(), to.array()) == Some(true) {
            let icy = entity.kind(host).is_some_and(|k| k.id(host).ends_with("ice_fairy"));
            let data = shot_full(form::CIRCLE, if icy { AQUA } else { WHITE }, 0.3, SHOT_DAMAGE, 0, 50, 0);
            let muzzle = eye + (to - eye).normalize() * 0.5;
            let aim = angle_to(muzzle, to);
            fired = Some((prey, Shot::new(muzzle, aim, 0.0, rotate_default(), 0.0, 9999, 0.7, 0.7, 0.0, V3::ZERO, data)));
        }
        towards(at, motion, to + out * STAND_OFF + v3(0.0, 1.5, 0.0), 0.35)
    } else if let Some(p) = anchor.filter(|_| patrols) {
        let to = match way {
            Some((to, until)) if now < until && (to - at).length() > 1.0 => to,
            _ => {
                let to = RNG.lock().map(|mut r| way_round(p, &mut r)).ok()?;
                way = Some((to, now + 200));
                to
            }
        };
        towards(at, motion, to, 0.16)
    } else if stays {
        // Down to the ground, and there she stays.
        let floor = crate::collider(host, level, at + v3(0.0, 0.1, 0.0), at - v3(0.0, 0.12, 0.0)).is_some();
        v3(0.0, if floor { 0.0 } else { -0.08 }, 0.0)
    } else if let Some(to) = beside {
        let apart = (to - at).length();
        let turn = f64::from(id % 16) * 0.3927;
        let place = to + v3(turn.cos() * 2.0, 1.0 + f64::from(id % 3) * 0.3, turn.sin() * 2.0);
        if apart > FAR {
            if let Some(spot) = [place, to + v3(-2.0, 0.5, 0.0), to + v3(0.0, 0.5, 2.0), to].into_iter().find(|p| air(host, level, *p)) {
                entity.teleport_to(host, spot.array(), None);
                entity.reset_fall_distance(host);
                return Some(());
            }
        }
        look = Some(to - at);
        if apart < NEAR { hover(motion, id, now) } else { towards(at, motion, place, if apart > 8.0 { 0.55 } else { 0.3 }) }
    } else {
        hover(motion, id, now)
    };
    let velocity = if stays && prey.is_none() && !patrols { velocity } else { safe_velocity(host, level, entity, at, velocity) };
    // Arcadian Dream moves hers itself, with their own minds off; those it never moved still have one.
    if entity.kind(host).is_some_and(|k| k.id(host).starts_with("arcadiandream:")) && mob.no_ai(host) == Some(false) {
        mob.set_no_ai(host, true);
    }
    entity.set_no_gravity(host, true);
    entity.reset_fall_distance(host);
    entity.set_velocity(host, velocity.array());
    let facing = look.unwrap_or(velocity);
    if facing.x.hypot(facing.z) > 0.02 {
        let yaw = yaw_of(facing.x, facing.z);
        entity.set_rotation(host, yaw, 0.0);
        entity.set_head_yaw(host, yaw);
    }
    if let Ok(mut friends) = FRIENDS.lock()
        && let Some(f) = friends.get_mut(&id)
    {
        (f.foe, f.way) = (foe, way);
        if let Some((prey, _)) = fired {
            (f.aimed, f.shot_at, f.foe) = (prey, now, Some((prey, now + PATIENCE)));
        }
    }
    if let Some((_, shot)) = fired
        && let Ok(mut shots) = SHOTS.lock()
    {
        shots.push((level.dimension_id().to_owned(), id, shot));
    }
    Some(())
}

/// In place, up and down a little.
fn hover(motion: V3, id: u32, now: u64) -> V3 {
    let beat = (now % 6_283) as f64 * 0.05 + f64::from(id);
    v3(motion.x * 0.7, beat.sin() * 0.015, motion.z * 0.7)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fairies_of_both_mods_can_be_friends() {
        for kind in ["thmobs:fairy", "thmobs:ice_fairy", "thmobs:woodland_fairy", "arcadiandream:fairy", "arcadiandream:sunflower_fairy"] {
            assert!(is_fairy(kind), "{kind}");
        }
        for kind in ["thmobs:cirno", "thmobs:familiar", "minecraft:allay", "other:fairy"] {
            assert!(!is_fairy(kind), "{kind}");
        }
    }

    #[test]
    fn tags_say_whose_she_is() {
        let tags = |all: &[&str]| all.iter().map(|t| (*t).to_owned()).collect::<Vec<_>>();
        assert_eq!(told(&tags(&["thmobs.friend.ff"])), None);
        assert_eq!(told(&tags(&[TAME_TAG])), Some((None, false)));
        assert_eq!(told(&tags(&[TAME_TAG, "thmobs.friend.ff", STAYS_TAG])), Some((Some(255), true)));
        assert_eq!(anchor_in("alice_dolls.anchor.-3.64.12"), Some([-3, 64, 12]));
        assert_eq!(anchor_in("alice_dolls.anchor.3.64"), None);
        assert_eq!(anchor_in("alice_dolls.anchor.1.2.3.4"), None);
    }

    #[test]
    fn a_friends_shot_hits_only_its_mark() {
        know(900_001, PLACES[0], Some(1), false);
        FRIENDS.lock().unwrap().get_mut(&900_001).unwrap().aimed = 77;
        assert!(!spares(900_001, 77) && spares(900_001, 78));
        left(900_001);
        assert!(spares(900_001, 77));
        assert!(!spares(900_002, 78));
    }

    #[test]
    fn she_patrols_within_the_anchors_range() {
        let mut rng = Rng::new(5);
        for _ in 0..200 {
            let away = (way_round([10, 64, -10], &mut rng) - v3(10.5, 64.5, -9.5)).length();
            assert!((4.0..ANCHOR_RANGE - 4.0).contains(&away), "{away}");
        }
        let eased = towards(V3::ZERO, V3::ZERO, v3(10.0, 0.0, 0.0), 0.3);
        assert!(eased.x > 0.1 && eased.x <= 0.3);
    }
}
