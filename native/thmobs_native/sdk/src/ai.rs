//! Danmaku combat and movement. Select a nearby enemy, keep at attack distance, and
//! advance the attack pattern while the enemy is visible. Shots and spell cards
//! wait in `FIRED` and `CASTS` for the level's tick.

mod aggro;
pub(crate) mod flight;
mod monsters;
mod phantom;

use aggro::{Aggro, LEASH};
use flight::{Flight, Flock, flock_kind};
pub(crate) use monsters::Hostility;
use monsters::Monsters;

use std::collections::HashMap;
use std::sync::{LazyLock, Mutex};

use mod_api::{EntityRef, GoalSpec, Host, LevelRef, LivingRef, MobRef, ServerHost};

use crate::attack::Atk;
use crate::mobs::{self, Pattern};
use crate::pattern::Fire;
use crate::shot::Shot;
use crate::vec::{Rng, V3, v3, vec_from_angle};

/// Shots fired this tick, by their mob.
pub static FIRED: Mutex<Vec<(u32, Shot, bool)>> = Mutex::new(Vec::new());
/// Spell cards declared this tick: the mob, the card.
pub static CASTS: Mutex<Vec<(u32, u32)>> = Mutex::new(Vec::new());

/// A boss's phase as the death hook last set it, for its goal to take up.
#[derive(Clone, Copy, Debug)]
pub struct Boss {
    pub phase: i32,
    pub counter: Option<i32>,
    pub invincible: i32,
    pub ai: Option<mobs::Ai>,
}

pub static BOSSES: LazyLock<Mutex<HashMap<u32, Boss>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

/// Each fighting mob's health and phase as its goal last saw them, for the classic bosses' bars: the
/// server has no other way to a mob's health.
pub static STATUS: LazyLock<Mutex<HashMap<u32, (f32, i32)>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

pub fn status(id: u32) -> Option<(f32, i32)> {
    STATUS.lock().ok().and_then(|s| s.get(&id).copied())
}

/// Bosses that caught one of their own Bewitching Power Spoiler scales coming back: regeneration and
/// strength, as the original gave.
pub static BUFFS: Mutex<Vec<u32>> = Mutex::new(Vec::new());

/// Whether a mob fires at the original's full rate: the old crow tengu and the classic bosses.
pub fn full_rate(id: &str) -> bool {
    id == "old_crow_tengu" || id.starts_with("classic_") || id == "yukari_great_doll"
}

/// The phase a mob is in, for the death hook: its start until a phase ends.
pub fn phase_of(id: u32, spec: &mobs::Mob) -> i32 {
    BOSSES
        .lock()
        .ok()
        .and_then(|b| b.get(&id).map(|b| b.phase))
        .unwrap_or_else(|| mobs::start_of(spec, id))
}

/// Whether the mob can't be hurt just now (a phase's first ticks).
pub fn invincible(id: u32) -> bool {
    BOSSES
        .lock()
        .ok()
        .and_then(|b| b.get(&id).map(|b| b.invincible > 0))
        .unwrap_or(false)
}

/// IDs used by the existing boss and projectile logic.
pub static DECOYS: LazyLock<Mutex<std::collections::HashSet<u32>>> =
    LazyLock::new(Default::default);
pub static OURS: LazyLock<Mutex<std::collections::HashSet<u32>>> = LazyLock::new(Default::default);

pub fn ours(id: u32) -> bool {
    OURS.lock().is_ok_and(|ours| ours.contains(&id))
}

static STATES: LazyLock<Mutex<HashMap<u32, (Danmaku, i32)>>> = LazyLock::new(Default::default);
static LAST_HURT: LazyLock<Mutex<HashMap<u32, u32>>> = LazyLock::new(Default::default);

pub fn pending(id: u32) {
    for set in [&*OURS, &*DECOYS] {
        if let Ok(mut set) = set.lock() {
            set.remove(&id);
        }
    }
    if let Ok(mut fired) = FIRED.lock() {
        fired.retain(|(owner, _, _)| *owner != id);
    }
    if let Ok(mut casts) = CASTS.lock() {
        casts.retain(|(owner, _)| *owner != id);
    }
    if let Ok(mut buffs) = BUFFS.lock() {
        buffs.retain(|owner| *owner != id);
    }
    if let Ok(mut states) = STATES.lock() {
        states.remove(&id);
    }
    if let Ok(mut hurt) = LAST_HURT.lock() {
        hurt.remove(&id);
    }
}

pub fn hurt_by(victim: u32, attacker: i32) {
    if let Ok(attacker) = u32::try_from(attacker)
        && attacker != 0
        && let Ok(mut hits) = LAST_HURT.lock()
    {
        hits.insert(victim, attacker);
    }
}

/// Touhou Items': on a turret's body, and with its id on its maker.
const TURRET_TAG: &str = "thkaguyamod.turret";
const TURRET_MAKER_TAG: &str = "thkaguyamod.turret_body.";

fn turrets(host: &dyn Host, players: &[PlayerView]) -> Vec<u32> {
    players
        .iter()
        .filter_map(|p| p.living.entity().tags(host))
        .flatten()
        .filter_map(|t| t.strip_prefix(TURRET_MAKER_TAG)?.parse().ok())
        .filter(|id| host.entity(*id).and_then(|e| e.tags(host)).is_some_and(|t| t.iter().any(|t| t == TURRET_TAG)))
        .collect()
}

struct MobFrame {
    entity: EntityRef,
    id: u32,
    position: V3,
    velocity: V3,
    eye_height: f64,
    age: i32,
    health: f32,
    yaw: f32,
    head_pitch: f32,
    no_gravity: bool,
    removed: bool,
    relocate: bool,
    persistent: bool,
    target: Option<u32>,
    buff: bool,
}

impl MobFrame {
    fn eye_y(&self) -> f64 {
        self.position.y + self.eye_height
    }
}

struct PlayerView {
    living: LivingRef,
    position: V3,
    eye: f64,
    sneaking: bool,
    attackable: bool,
}

fn configure(host: &mut dyn ServerHost, mob: MobRef, spec: &mobs::Mob) {
    for goal in mob.goals(host).unwrap_or_default() {
        let _ = mob.remove_goal(host, &goal.id);
    }
    for goal in mob.target_goals(host).unwrap_or_default() {
        let _ = mob.remove_target_goal(host, &goal.id);
    }
    mob.add_goal(host, 0, &GoalSpec::Float);
    if spec.npc {
        mob.add_goal(
            host,
            5,
            &GoalSpec::Stroll {
                speed: 0.5,
                interval: 120,
                water_avoiding: None,
                swim: false,
                flying: false,
            },
        );
        mob.add_goal(
            host,
            6,
            &GoalSpec::LookAtPlayer {
                range: 8.0,
                probability: 0.02,
                only_horizontal: false,
                mobs: false,
                only: None,
            },
        );
    }
}

pub(crate) const PACK_TAG: &str = "thmobs:fairy_pack/";

pub(crate) fn uses_pack_aggro(spec: &mobs::Mob) -> bool {
    crate::flower_spawn::is_fairy(spec)
}

#[derive(Clone, Copy)]
struct PackAlert {
    target: u32,
    by_hit: bool,
}

fn pack_alerts(
    host: &mut dyn ServerHost,
    tracked: &[(u32, &mobs::Mob)],
    level: LevelRef,
    players: &[PlayerView],
) -> HashMap<u32, PackAlert> {
    use crate::spatial::{Grid, swept};
    use std::collections::HashSet;

    const CALL_RADIUS: f64 = 9.0;
    struct Member {
        id: u32,
        entity: EntityRef,
        at: V3,
        eye: f64,
        pack: Option<String>,
        detection: f64,
    }
    let mut members = Vec::new();
    let mut grid = Grid::default();
    for &(id, spec) in tracked {
        if !uses_pack_aggro(spec) || crate::friend::tame(id) {
            continue;
        }
        let Some(entity) = host.entity(id) else { continue };
        let Some(at) = entity.position(host) else { continue };
        if !host.living(entity).and_then(|living| living.health(host)).is_some_and(|hp| hp > 0.0) {
            continue;
        }
        let tags = entity.tags(host).unwrap_or_default();
        let pack = tags.iter().find(|tag| tag.starts_with(PACK_TAG)).cloned();
        grid.insert([at; 2]);
        members.push(Member {
            id,
            entity,
            at: V3::from_array(at),
            eye: at[1] + entity.eye_height(host).unwrap_or(1.62),
            pack,
            detection: spec.ai.detection_distance,
        });
    }
    if members.is_empty() {
        return HashMap::new();
    }
    let hits = LAST_HURT.lock().map(|hits| hits.clone()).unwrap_or_default();
    let previous = STATES.lock().map(|states| {
        members.iter().filter_map(|member| {
            Some((member.id, states.get(&member.id)?.0.aggro.id()?))
        }).collect::<HashMap<_, _>>()
    }).unwrap_or_default();
    let valid_player = |id| players.iter().any(|player| player.attackable && player.living.entity().id() == id);
    let mut packs = HashMap::<&str, Vec<usize>>::new();
    for (i, member) in members.iter().enumerate() {
        if let Some(pack) = member.pack.as_deref() {
            packs.entry(pack).or_default().push(i);
        }
    }
    let mut scratch = Vec::new();
    let mut alerts = HashMap::<u32, (u8, f64, PackAlert)>::new();
    for source in &members {
        let resolves = |id| {
            let entity = host.entity(id)?;
            if ours(id) || (entity.kind(host)?.id(host) == "minecraft:player" && !valid_player(id)) {
                return None;
            }
            Foe::mob(host, level, source.at, id, LEASH)
        };
        let candidate = hits.get(&source.id).copied().and_then(resolves).map(|foe| (0, foe))
            .or_else(|| {
                let foe = resolves(*previous.get(&source.id)?)?;
                let sees = level.line_of_sight(host, [source.at.x, source.eye, source.at.z],
                    [foe.at.x, foe.eye, foe.at.z]) == Some(true);
                sees.then_some((1, foe))
            })
            .or_else(|| {
                players.iter().filter(|player| player.attackable).filter_map(|player| {
                    let distance = (player.position - source.at).length();
                    (distance <= source.detection && distance <= LEASH
                        && level.line_of_sight(host, [source.at.x, source.eye, source.at.z],
                        [player.position.x, player.eye, player.position.z]) == Some(true))
                        .then_some((distance, player.living.entity().id()))
                }).min_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)))
                .and_then(|(_, id)| resolves(id)).map(|foe| (2, foe))
            });
        let Some((rank, foe)) = candidate else { continue };
        let target = PackAlert { target: foe.id, by_hit: rank == 0 };
        let mut alert = |other: &Member| {
            let distance = (other.at - foe.at).length();
            if other.id == source.id || distance > LEASH {
                return;
            }
            let best = alerts.entry(other.id).or_insert((rank, distance, target));
            if (rank, distance, target.target) < (best.0, best.1, best.2.target) {
                *best = (rank, distance, target);
            }
        };
        if let Some(pack) = source.pack.as_deref().and_then(|pack| packs.get(pack)) {
            for &i in pack {
                alert(&members[i]);
            }
        }
        let at = source.at.array();
        for &i in grid.query(swept(at, at, CALL_RADIUS), &mut scratch) {
            if (members[i].at - source.at).length() <= CALL_RADIUS {
                alert(&members[i]);
            }
        }
    }
    alerts.into_iter().map(|(id, (_, _, alert))| (id, alert)).collect()
}

pub fn tick_level(
    host: &mut dyn ServerHost,
    level: LevelRef,
    tracked: &[(u32, &'static mobs::Mob)],
    flowers: &mut crate::flower_spawn::FlowerSpawns,
) {
    if tracked.is_empty() {
        return;
    }
    let players: Vec<_> = level
        .online_players(host)
        .unwrap_or_default()
        .into_iter()
        .filter_map(|player| {
            let mode = player.game_mode(host)?;
            if mode == mod_api::GameMode::Spectator {
                return None;
            }
            let entity = player.entity();
            let living = host.living(entity)?;
            if living.health(host)? <= 0.0 {
                return None;
            }
            let position = V3::from_array(entity.position(host)?);
            Some(PlayerView {
                living,
                position,
                eye: position.y + entity.eye_height(host)?,
                sneaking: player.is_secondary_use_active(host) == Some(true),
                attackable: crate::player_attackable(mode),
            })
        })
        .collect();
    let turrets = turrets(host, &players);
    let pack_alerts = pack_alerts(host, tracked, level, &players);
    let familiar_alerts = crate::familiars::alerts(host, level, tracked);
    let ids = tracked.iter().map(|&(id, _)| id);
    if let Ok(mut ours) = OURS.lock() {
        ours.extend(ids);
    }
    let hostiles = crate::tracked_hostiles(level.dimension_id());
    // Split scans across three batches and only index monsters on scan ticks.
    let tick = level.game_time(host).unwrap_or_default();
    let monsters = (tick % 4 == 0).then(|| Monsters::snapshot(host, &hostiles));
    let mut flock = Flock::default();
    for &(id, spec) in tracked {
        if let Some(kind) = flock_kind(spec)
            && let Some(entity) = host.entity(id)
            && host.living(entity).and_then(|living| living.health(host)).is_some_and(|hp| hp > 0.0)
            && let Some(at) = entity.position(host)
        {
            flock.insert(id, kind, V3::from_array(at));
        }
    }
    let mut scratch = Vec::new();
    for &(id, spec) in tracked {
        let Some(entity) = host.entity(id) else { continue };
        let (Some(mob), Some(living), Some(position), Some(velocity)) = (
            host.mob(entity),
            host.living(entity),
            entity.position(host),
            entity.velocity(host),
        ) else {
            continue;
        };
        let Some(health) = living.health(host) else {
            continue;
        };
        if health <= 0.0 || mob.ai_paused(host) == Some(true) {
            continue;
        }
        // A friend's own ways are in `friend`.
        if crate::friend::tame(id) {
            if let Ok(mut states) = STATES.lock() {
                let (state, ticks) = states.entry(id).or_insert_with(|| (Danmaku::new(spec, id), 0));
                if *ticks == 0 {
                    configure(host, mob, spec);
                }
                *ticks += 1;
                state.aggro.clear();
            }
            let age = i64::from(entity.tick_count(host).unwrap_or(0));
            crate::voices::tick(host, level, entity, spec, position, age);
            continue;
        }
        let [yaw, pitch] = entity.rotation(host).unwrap_or_default();
        let mut frame = MobFrame {
            entity,
            id: entity.id(),
            position: V3::from_array(position),
            velocity: V3::from_array(velocity),
            eye_height: entity.eye_height(host).unwrap_or(1.62),
            age: entity.tick_count(host).unwrap_or(0),
            health,
            yaw,
            head_pitch: pitch,
            no_gravity: spec.ai.flying_height > 0,
            removed: false,
            relocate: false,
            persistent: mob.persistence_required(host).unwrap_or(false),
            target: None,
            buff: false,
        };
        let closest = players.iter().min_by(|a, b| {
            (a.position - frame.position)
                .length()
                .total_cmp(&(b.position - frame.position).length())
        });
        let kind = flock_kind(spec);
        let neighbor = kind.and_then(|kind| flock.nearest(&frame, kind, &mut scratch));
        if let Ok(mut states) = STATES.lock() {
            let (state, ticks) = states
                .entry(frame.id)
                .or_insert_with(|| (Danmaku::new(spec, frame.id), 0));
            if *ticks == 0 {
                configure(host, mob, spec);
            }
            *ticks += 1;
            if let Some(velocity) = flowers.velocity(host, level, frame.id, frame.position) {
                state.aggro.clear();
                frame.no_gravity = true;
                frame.velocity = velocity;
                if velocity.x.abs() + velocity.z.abs() > 0.01 {
                    frame.yaw = crate::vec::yaw_of(velocity.x, velocity.z);
                }
            } else if let Some(motion) = flowers.returns.motion(host, level, id, frame.position) {
                state.aggro.clear();
                match motion {
                    crate::flower_spawn::ReturnMotion::Disappear => frame.removed = true,
                    crate::flower_spawn::ReturnMotion::Fly { velocity, look } => {
                        frame.no_gravity = true;
                        frame.velocity = velocity;
                        frame.yaw = crate::vec::yaw_of(-look.x, look.z);
                        frame.head_pitch = -crate::vec::pitch_of(look.x, look.y, look.z);
                    }
                }
            } else if spec.id == "cursed_decoy_doll" {
                frame.velocity.x = 0.0;
                frame.velocity.z = 0.0;
                frame.removed = *ticks > 180;
                if let Ok(mut decoys) = DECOYS.lock() {
                    if frame.removed {
                        decoys.remove(&frame.id);
                    } else {
                        decoys.insert(frame.id);
                    }
                }
            } else if spec.id == "yin_yang_orb" {
                frame.no_gravity = true;
                if let Some(player) = closest {
                    let [yaw, pitch] = player.living.entity().rotation(host).unwrap_or_default();
                    let radius = if player.sneaking { 1.0 } else { 3.0 };
                    let radial = crate::vec::rotation_vector_from_angle(
                        yaw,
                        pitch,
                        -*ticks as f32 * 7.5,
                        radius,
                    );
                    frame.position = player.position + v3(radial.x, 0.8, radial.z);
                    frame.yaw = yaw;
                    frame.velocity = V3::ZERO;
                } else {
                    frame.removed = true;
                }
            } else if !spec.npc {
                let monster = if let Some(monsters) = &monsters
                    && state.aggro.id().is_none()
                    && (tick.div_euclid(4) + i64::from(id)).rem_euclid(3) == 0
                {
                    let detection = state.ai.detection_distance;
                    let radius = match spec.id {
                        "fairy" | "woodland_fairy" | "sunflower_fairy" | "phantom" | "familiar" | "ice_familiar" => detection,
                        _ => detection.max(12.0),
                    };
                    monsters.closest(host, level, &frame, radius.min(LEASH), &mut scratch)
                } else {
                    None
                };
                let targets = TargetInputs {
                    players: &players,
                    closest,
                    pack: pack_alerts.get(&id).copied(),
                    familiar: familiar_alerts.get(&id).copied(),
                    monster,
                    turrets: &turrets,
                };
                state.tick(&mut frame, host, level, targets);
                state.fly(&mut frame, host, level, kind, neighbor);
            }
        }
        crate::voices::tick(
            host, level, entity, spec, frame.position.array(), frame.age as i64,
        );
        if frame.removed {
            entity.discard(host);
            crate::forget(entity.id());
            pending(entity.id());
            continue;
        }
        if frame.health <= 0.0 {
            entity.hurt(
                host,
                "minecraft:on_fire",
                health.max(1.0) * 10.0,
                None,
                None,
            );
            continue;
        }
        if frame.buff {
            crate::apply_effect(host, entity, "minecraft:regeneration", 400, 1);
            crate::apply_effect(host, entity, "minecraft:strength", 400, 1);
        }
        if !spec.npc {
            entity.set_no_gravity(host, frame.no_gravity);
            if frame.no_gravity {
                entity.reset_fall_distance(host);
            }
            entity.set_velocity(host, frame.velocity.array());
            if spec.id == "yin_yang_orb" || frame.relocate {
                entity.teleport_to(
                    host,
                    frame.position.array(),
                    Some([frame.yaw, frame.head_pitch]),
                );
            } else {
                entity.set_rotation(host, frame.yaw, frame.head_pitch);
                // The renderer uses the mob's independent head yaw, which set_rotation
                // leaves alone. Keep the raven's head pointed where its combat AI aims.
                if spec.id == "hell_raven" && frame.target.is_some() {
                    entity.set_head_yaw(host, frame.yaw);
                }
            }
            let target = frame.target.and_then(|id| host.entity(id)).and_then(|entity| host.living(entity));
            mob.set_target(host, target);
        }
    }
    lure_to_decoys(host, tracked, &hostiles);
}

/// A monster's vanilla targeting on either of the THMobs templates. The
/// trader template is prey for the undead and raiders listed below. Zoglins
/// and withers can also hunt allay-based fairies. Wardens and an evoker's
/// vexes can acquire either template through anger or an owner's target.
fn natural_enemy(kind: &str) -> bool {
    matches!(kind,
        "minecraft:zombie" | "minecraft:husk" | "minecraft:zombie_villager" | "minecraft:drowned"
        | "minecraft:pillager" | "minecraft:vindicator" | "minecraft:evoker"
        | "minecraft:illusioner" | "minecraft:ravager" | "minecraft:vex"
        | "minecraft:zoglin" | "minecraft:wither" | "minecraft:warden"
    )
}

/// The broad monster roster survives solely for the cursed decoy's lure.
pub(crate) fn hostility(kind: &str) -> Option<Hostility> {
    if natural_enemy(kind) {
        return Some(Hostility::NaturalEnemy);
    }
    let id = kind.strip_prefix("minecraft:")?;
    matches!(
        id,
        "blaze"
            | "bogged"
            | "breeze"
            | "cave_spider"
            | "creaking"
            | "elder_guardian"
            | "ender_dragon"
            | "endermite"
            | "ghast"
            | "guardian"
            | "hoglin"
            | "magma_cube"
            | "parched"
            | "phantom"
            | "piglin_brute"
            | "shulker"
            | "silverfish"
            | "skeleton"
            | "slime"
            | "spider"
            | "stray"
            | "witch"
            | "wither_skeleton"
            | "giant"
            | "camel_husk"
            | "zombie_nautilus"
    ).then_some(Hostility::DecoyOnly)
}

fn lure_to_decoys(
    host: &mut dyn ServerHost,
    ours: &[(u32, &mobs::Mob)],
    hostiles: &[(u32, Hostility)],
) {
    use crate::spatial::{Grid, swept};

    let decoys = DECOYS.lock().unwrap_or_else(|err| err.into_inner());
    if decoys.is_empty() || hostiles.is_empty() {
        return;
    }
    let priority: Vec<_> = ours.iter().filter_map(|&(id, _)| {
        if !decoys.contains(&id) {
            return None;
        }
        let entity = host.entity(id)?;
        let living = host.living(entity)?;
        if living.health(host)? <= 0.0 {
            return None;
        }
        Some((living, V3::from_array(entity.position(host)?)))
    }).collect();
    drop(decoys);
    if priority.is_empty() {
        return;
    }

    let use_grid = priority.len() > 16;
    let mut grid = Grid::default();
    if use_grid {
        for &(_, pos) in &priority {
            let at = pos.array();
            grid.insert(swept(at, at, 40.0));
        }
    }
    let all: Vec<_> = (0..priority.len()).collect();
    let mut candidates = Vec::new();
    for &(id, _) in hostiles {
        let Some(entity) = host.entity(id) else { continue };
        let Some(mob) = host.mob(entity) else { continue };
        let Some(at) = entity.position(host) else { continue };
        let pos = V3::from_array(at);
        let nearby = if use_grid { grid.query([at, at], &mut candidates) } else { &all };
        let near = nearby.iter()
            .map(|&i| priority[i])
            .map(|(target, to)| (target, (to - pos).length()))
            .filter(|(_, distance)| *distance <= 40.0)
            .min_by(|a, b| a.1.total_cmp(&b.1));
        if let Some((target, _)) = near {
            mob.set_target(host, Some(target));
        }
    }
}

/// How much of the original's rate of fire the mobs keep: their attacks, and the spell cards they
/// declare, advance on this share of ticks, so every pattern keeps its shape, only slower.
pub const PACE: f32 = 0.35;

const DESPAWN_FAR: f64 = 128.0;
const DESPAWN_NEAR: f64 = 32.0;
/// `THKaguyaConfig.danmakuLevel`: 1 easy, 2 normal, 3 hard, 4 lunatic. Miko changes it.
pub static LEVEL: std::sync::atomic::AtomicI32 = std::sync::atomic::AtomicI32::new(2);

pub fn level() -> i32 {
    LEVEL.load(std::sync::atomic::Ordering::Relaxed)
}

#[derive(Clone, Debug)]
pub struct Danmaku {
    spec: &'static mobs::Mob,
    ai: mobs::Ai,
    phase: i32,
    pattern: Pattern,
    span: i32,
    aggro: Aggro,
    counter: i32,
    move_vec: V3,
    move_timer: i32,
    move_timer_max: i32,
    stop: bool,
    mem: [i32; 4],
    rng: Rng,
    /// Toward the next tick its attack advances on (`PACE`).
    pace: f32,
    flight: Flight,
    phantom: phantom::Combat,
}

/// The combat target and the positions to look and fire at.
struct Foe {
    id: u32,
    at: V3,
    eye: f64,
    middle: f64,
    velocity: V3,
}

impl Foe {
    fn mob(host: &dyn Host, level: LevelRef, from: V3, id: u32, range: f64) -> Option<Self> {
        let entity = host.entity(id)?;
        let living = host.living(entity)?;
        let at = V3::from_array(entity.position(host)?);
        if entity.level(host) != Some(level) || living.health(host)? <= 0.0 || (at - from).length() > range {
            return None;
        }
        let bounds = crate::bounds(host, entity)?;
        Some(Self {
            id,
            at,
            eye: at.y + entity.eye_height(host).unwrap_or(1.62),
            middle: (bounds[0][1] + bounds[1][1]) / 2.0,
            velocity: V3::from_array(entity.velocity(host).unwrap_or_default()),
        })
    }

    fn visible(&self, host: &dyn Host, level: LevelRef, mob: &MobFrame) -> bool {
        level.line_of_sight(host, [mob.position.x, mob.eye_y(), mob.position.z], [self.at.x, self.eye, self.at.z]) == Some(true)
    }
}

struct TargetInputs<'a> {
    players: &'a [PlayerView],
    closest: Option<&'a PlayerView>,
    pack: Option<PackAlert>,
    familiar: Option<u32>,
    monster: Option<u32>,
    /// The turrets of Touhou Items' wrench that stand here.
    turrets: &'a [u32],
}

impl Danmaku {
    pub fn new(spec: &'static mobs::Mob, id: u32) -> Danmaku {
        let mut rng = Rng::new(u64::from(id).wrapping_mul(0x2545_F491_4F6C_DD1D) ^ 0x7A11);
        let level = &mobs::FAIRY_PATTERNS[(level() - 1) as usize];
        let pattern = level[rng.int(level.len() as u32) as usize];
        let phase = mobs::start_of(spec, id);
        let ai = spec
            .start_ai
            .iter()
            .find(|(p, _)| *p == phase)
            .map_or(spec.ai, |(_, a)| *a);
        Danmaku {
            spec,
            ai,
            phase,
            pattern,
            span: pattern.span,
            aggro: Aggro::default(),
            counter: 0,
            move_vec: V3::ZERO,
            move_timer: 0,
            move_timer_max: 0,
            stop: false,
            mem: [0; 4],
            rng,
            pace: 0.0,
            flight: Flight::default(),
            phantom: phantom::Combat::default(),
        }
    }

    fn glide(&mut self, dir: V3, speed: f64, time: i32) {
        self.move_vec = dir * speed;
        self.move_timer = time;
        self.move_timer_max = time;
    }

    /// Take up a phase the death hook set.
    fn follow_boss(&mut self, id: u32) {
        let Ok(mut bosses) = BOSSES.lock() else {
            return;
        };
        let Some(b) = bosses.get_mut(&id) else { return };
        if b.invincible > 0 {
            b.invincible -= 1;
        }
        if b.phase != self.phase {
            self.phase = b.phase;
            self.stop = false;
        }
        if let Some(c) = b.counter.take() {
            self.counter = c;
        }
        if let Some(a) = b.ai.take() {
            self.ai = a;
        }
    }
}

fn air(host: &dyn Host, level: LevelRef, x: i32, y: i32, z: i32) -> bool {
    crate::block_id(host, level, [x, y, z]).is_some_and(|block| block.ends_with("air"))
}

/// `getPosYFromEye`.
fn shot_y(eye_y: f64, pitch: f32) -> f64 {
    let p = f64::from(pitch).to_radians();
    eye_y + p.sin() * -0.5 + p.cos() * -0.5
}

impl Danmaku {
    fn fly(
        &mut self,
        mob: &mut MobFrame,
        host: &dyn Host,
        level: LevelRef,
        kind: Option<flight::FlockKind>,
        neighbor: Option<(u32, V3, f64)>,
    ) {
        if !mob.no_gravity || mob.removed || mob.health <= 0.0 {
            return;
        }
        if mob.target.is_none() {
            self.stop = false;
            self.move_timer = 0;
            self.flight.idle(host, level, mob, kind, neighbor, &mut self.rng);
        } else {
            self.flight.combat();
        }
        if let Some(kind) = kind && !self.stop {
            self.flight.spread(mob, neighbor, &mut self.rng, kind);
        }
        let wanted = if kind == Some(flight::FlockKind::Phantom) {
            flight::limited(mob.velocity, flight::IDLE_SPEED)
        } else {
            mob.velocity
        };
        mob.velocity = flight::safe_velocity(host, level, mob.entity, mob.position, wanted);
        if self.spec.id != "hell_raven" || self.stop {
            return;
        }
        if mob.velocity.length() < 0.01 && mob.age % 10 == 0
            && let Some(at) = flight::raven_escape(host, level, mob.entity, mob.position)
        {
            mob.position = at;
            mob.relocate = true;
            self.move_timer = 0;
            return;
        }
        if wanted.x.hypot(wanted.z) > 0.04 && mob.velocity.x.hypot(mob.velocity.z) < 0.025 {
            if let Some(heading) = flight::raven_detour(host, level, mob.entity, mob.position, wanted) {
                if mob.target.is_some() {
                    self.glide(heading, 0.28, 12);
                }
                self.flight.rethink_soon();
                mob.velocity = heading * 0.18;
            }
        }
    }

    fn choose_foe(
        &mut self,
        mob: &MobFrame,
        host: &dyn Host,
        level: LevelRef,
        inputs: TargetInputs<'_>,
    ) -> Option<(Foe, bool)> {
        let attacker = LAST_HURT.lock().ok().and_then(|mut hits| hits.remove(&mob.id));

        let resolve = |id| {
            let entity = host.entity(id)?;
            let kind = entity.kind(host)?.id(host);
            let eligible = if kind == "minecraft:player" {
                inputs.players.iter().any(|player| player.attackable && player.living.entity().id() == id)
            } else {
                inputs.turrets.contains(&id) || natural_enemy(&kind) && monsters::targeting_thmobs(host, entity)
            };
            if !eligible {
                return None;
            }
            Foe::mob(host, level, mob.position, id, LEASH)
        };
        if let Some(attacker) = attacker.filter(|id| !ours(*id)).and_then(resolve) {
            self.aggro.engage(attacker.id, true);
        } else if !self.aggro.retaliation()
            && let Some(alert) = inputs.pack.filter(|alert| alert.by_hit)
            && let Some(foe) = resolve(alert.target)
            && (self.aggro.permits_alert(foe.id) || foe.visible(host, level, mob))
        {
            self.aggro.engage(foe.id, false);
        }
        if let Some(id) = self.aggro.id() {
            if let Some(foe) = resolve(id) {
                let sees = foe.visible(host, level, mob);
                if self.aggro.observe(sees) {
                    return Some((foe, sees));
                }
            }
            self.aggro.disengage();
            self.move_timer = 0;
            self.stop = false;
            return None;
        }

        let nearby_player = inputs.players.iter()
            .filter(|player| player.attackable)
            .filter_map(|player| {
                let distance = (player.position - mob.position).length();
                (distance <= self.ai.detection_distance)
                    .then_some((player.living.entity().id(), distance))
            })
            .min_by(|a, b| a.1.total_cmp(&b.1));
        // A turret nearer than any player is what it goes for.
        let nearby_turret = inputs.turrets.iter()
            .filter_map(|id| {
                let distance = (V3::from_array(host.entity(*id)?.position(host)?) - mob.position).length();
                (distance <= self.ai.detection_distance && nearby_player.is_none_or(|p| distance < p.1)).then_some((*id, distance))
            })
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(id, _)| id);
        let nearby_player = nearby_player.map(|(id, _)| id);
        let choices = [
            (inputs.pack.map(|alert| alert.target), true),
            (inputs.familiar, true),
            (inputs.monster, false),
            (nearby_turret, false),
            (nearby_player, false),
        ];
        for (id, alerted) in choices {
            let Some(foe) = id.and_then(resolve) else { continue };
            let sees = foe.visible(host, level, mob);
            if sees || (alerted && self.aggro.permits_alert(foe.id)) {
                self.aggro.engage(foe.id, false);
                self.aggro.observe(sees);
                return Some((foe, sees));
            }
        }
        None
    }

    fn tick(
        &mut self,
        m: &mut MobFrame,
        host: &mut dyn ServerHost,
        world: LevelRef,
        targets: TargetInputs<'_>,
    ) {
        if m.health <= 0.0 {
            return;
        }
        self.follow_boss(m.id);
        if let Ok(mut o) = OURS.lock() {
            o.insert(m.id);
        }
        if self.spec.classic() {
            if let Ok(mut s) = STATUS.lock() {
                s.insert(m.id, (m.health, self.phase));
            }
            let buffed = BUFFS.lock().is_ok_and(|mut b| {
                let had = b.contains(&m.id);
                b.retain(|id| *id != m.id);
                had
            });
            if buffed {
                m.buff = true;
            }
        }
        if !m.persistent
            && let Some(p) = targets.closest.map(|p| p.position)
        {
            let d = ((p.x - m.position.x).powi(2)
                + (p.y - m.position.y).powi(2)
                + (p.z - m.position.z).powi(2))
            .sqrt();
            if d > DESPAWN_FAR || (d > DESPAWN_NEAR && self.rng.int(800) == 0) {
                m.removed = true;
                return;
            }
        }
        let (x, y, z) = (
            m.position.x.floor() as i32,
            m.position.y.floor() as i32,
            m.position.z.floor() as i32,
        );
        // A phantom fades in the sun.
        if self.spec.burns
            && crate::daytime(world.day_time(host).unwrap_or_default())
            && world.can_see_sky(host, [x, y + 1, z]) == Some(true)
            && self.rng.float() * 30.0 < 1.2
        {
            m.health = 0.0;
            return;
        }
        m.no_gravity = self.ai.flying_height > 0;

        if self.move_timer > 0 {
            let rate = (f64::from(self.move_timer) / f64::from(self.move_timer_max)
                * std::f64::consts::FRAC_PI_2)
                .cos();
            m.velocity.x = self.move_vec.x * rate;
            m.velocity.z = self.move_vec.z * rate;
            m.velocity.y += self.move_vec.y * rate * 0.1;
            self.move_timer -= 1;
        } else {
            m.velocity.x *= 0.5;
            m.velocity.z *= 0.5;
        }
        if self.stop {
            m.velocity.x = 0.0;
            m.velocity.y = 0.0;
            m.velocity.z = 0.0;
        }

        let foe = self.choose_foe(m, host, world, targets);
        m.target = foe.as_ref().map(|(target, _)| target.id);
        if self.spec.id == "phantom" {
            if let Some((foe, visible)) = foe {
                self.phantom.tick(host, world, m, &foe, visible, &mut self.rng);
            } else {
                self.phantom.clear();
            }
            return;
        }
        if self.ai.flying_height > 0 && !self.stop {
            let mut height = 0;
            while height < 8 && air(host, world, x, y - height, z) {
                height += 1;
            }
            m.velocity.y *= 0.82;
            let foe_y = foe.as_ref().map(|(target, _)| target.at.y);
            if let Some(foe_y) = foe_y
                && height > self.ai.flying_height
            {
                m.velocity.y += ((foe_y - m.position.y) * 0.01).clamp(-0.045, 0.045);
            } else if height < self.ai.flying_height {
                m.velocity.y += 0.035;
            }
        }

        let Some((p, sees)) = foe else { return };
        let eye = m.eye_y();
        let (dx, dy, dz) = (p.at.x - m.position.x, p.eye - eye, p.at.z - m.position.z);
        let yaw = (-(dx.atan2(dz)) as f32).to_degrees();
        let pitch = (-(dy.atan2((dx * dx + dz * dz).sqrt())) as f32).to_degrees();
        if !self.stop {
            m.yaw = yaw;
            m.head_pitch = pitch;
        }

        // The attack goes on only on its share of ticks.
        // The old crow tengu and the classic bosses fire at the original's full rate.
        self.pace += if full_rate(self.spec.id) { 1.0 } else { PACE };
        let advance = self.pace >= 1.0;
        if advance {
            self.pace -= 1.0;
        }
        if sees && advance {
            let wet = crate::block_id(host, world, [x, y, z])
                .is_some_and(|block| block.contains("water"));
            if self.counter >= 0 && self.phase != 127 {
                let mut fired = Vec::new();
                let mut atk = Atk {
                    c: self.counter,
                    level: level(),
                    phase: self.phase,
                    pos: v3(m.position.x, shot_y(eye, m.head_pitch), m.position.z),
                    feet: v3(m.position.x, m.position.y, m.position.z),
                    yaw: m.yaw,
                    pitch: m.head_pitch,
                    ticks: m.age as i32,
                    target: Some(v3(p.at.x, p.middle, p.at.z)),
                    fire: Fire {
                        out: &mut fired,
                        rng: &mut self.rng,
                    },
                    span: self.span,
                    pattern: self.pattern,
                    glide: None,
                    stop: None,
                    card: None,
                    sound: false,
                    wet,
                    mem: &mut self.mem,
                };
                (self.spec.attack)(&mut atk);
                let (c, span, glide, stop, card, sound) =
                    (atk.c, atk.span, atk.glide, atk.stop, atk.card, atk.sound);
                self.counter = c;
                self.span = span;
                if let Some((dir, speed, time)) = glide {
                    self.glide(dir, speed, time);
                }
                if let Some(s) = stop {
                    self.stop = s;
                }
                if let Some(card) = card
                    && let Ok(mut q) = CASTS.lock()
                {
                    q.push((m.id, card));
                }
                if !fired.is_empty()
                    && let Ok(mut q) = FIRED.lock()
                {
                    let mut first = sound;
                    for s in fired {
                        q.push((m.id, s, std::mem::take(&mut first)));
                    }
                }
            }
            self.counter += 1;
            if self.spec.fairy_counter && self.counter > self.span {
                self.counter = 0;
            }
        }

        if self.stop {
            return;
        }
        if self.move_timer <= 0 && !sees {
            let dir = vec_from_angle(self.rng.float() * 360.0, self.rng.float() * 50.0 - 25.0, 1.0);
            self.glide(dir, self.ai.speed, 30);
        }
        if self.move_timer <= 0 && self.ai.attack_distance > 0.0 {
            let d = (dx * dx + (p.at.y - m.position.y).powi(2) + dz * dz).sqrt();
            let a = self.ai.attack_distance;
            if d < a {
                self.glide(
                    vec_from_angle(yaw + 180.0, pitch, 1.0),
                    self.ai.speed * 0.3 * (1.0 - d / a),
                    15,
                );
            } else {
                self.glide(
                    vec_from_angle(yaw, pitch, 1.0),
                    self.ai.speed * 0.5 * (d / a),
                    15,
                );
            }
        }
    }
}
