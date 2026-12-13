use std::{
    collections::HashMap,
    sync::{LazyLock, OnceLock},
};

use mod_api::{
    AttachmentHolder, AttachmentQueries, AttachmentType, ClientHost, EntityRef, Holder, ITEM_STACKS, ItemResource, ItemStack, StackList, LevelRef, LightLayer, ParticleKey, ParticleOptions, Registrar, ServerHost, SoundSource,
};

use crate::{
    MIN_PLAYER_SPAWN_DISTANCE, PlayerView, TORCH_SPAWN_RADIUS,
    config::Config,
    mobs::{Light, Mob},
    vec::{Rng, V3, v3},
};

mod returning;
pub(crate) use returning::{Motion as ReturnMotion, Returns};

const SEARCH_RADIUS: i32 = 9;
const PATH_SAMPLES: u8 = 8;

// Synced by Arcadian Dream for the custom hand layer.
static FLOWER: AttachmentType<StackList<ItemResource>> = AttachmentType {
    namespace: "arcadiandream",
    name: "fairy_flower",
    default: Vec::new,
    codec: Some(ITEM_STACKS),
    copy_on_death: false,
    sync: true,
};

pub fn held(host: &dyn ClientHost, entity: EntityRef) -> Option<ItemStack> {
    let items = host.query(&FLOWER).ok()?.get(AttachmentHolder::Entity(entity)).ok()??;
    let (item, count) = items.first()?.as_ref()?;
    item.to_stack(*count)
}

// Set by Arcadian Dream when a player gives a flower to a pack member.
static PACIFIED_ARRIVALS: AttachmentType<HashMap<String, i64>> = AttachmentType {
    namespace: "arcadiandream",
    name: "pacified_fairy_arrivals",
    default: HashMap::new,
    codec: None,
    copy_on_death: false,
    sync: false,
};

static OFFSETS: LazyLock<Vec<[i32; 3]>> = LazyLock::new(|| offsets(SEARCH_RADIUS));

fn offsets(radius: i32) -> Vec<[i32; 3]> {
    let mut offsets = Vec::new();
    for x in -radius..=radius {
        for y in -radius..=radius {
            for z in -radius..=radius {
                if x * x + y * y + z * z <= radius * radius {
                    offsets.push([x, y, z]);
                }
            }
        }
    }
    offsets.sort_unstable_by_key(|&[x, y, z]| x * x + y * y + z * z);
    offsets
}

static POOF: OnceLock<ParticleKey> = OnceLock::new();

pub(crate) fn register(registrar: &mut dyn Registrar) {
    let _ = POOF.set(registrar.particle_key("minecraft:poof"));
}

fn poof(host: &mut dyn ServerHost, level: LevelRef, at: V3) {
    if let Some(&kind) = POOF.get() {
        level.send_particles(
            host,
            &ParticleOptions::simple(kind),
            None,
            (at + v3(0.0, 0.45, 0.0)).array(),
            [0.18, 0.23, 0.18],
            0.015,
            10,
        );
    }
}

#[derive(Clone, Copy)]
struct Path {
    start: V3,
    bend: V3,
    end: V3,
}

impl Path {
    fn at(self, t: f64) -> V3 {
        self.start
            .lerp(self.bend, t)
            .lerp(self.bend.lerp(self.end, t), t)
    }

    fn clear(self, host: &dyn ServerHost, level: LevelRef) -> bool {
        let mut previous = self.start;
        for step in 1..=PATH_SAMPLES {
            let next = self.at(f64::from(step) / f64::from(PATH_SAMPLES));
            if !clear_step(host, level, previous, next) {
                return false;
            }
            previous = next;
        }
        true
    }
}

pub(crate) struct Site {
    flower: [i32; 3],
    paths: Vec<Path>,
    next_path: usize,
    due: i64,
}

impl Site {
    pub(crate) fn find(
        host: &dyn ServerHost,
        level: LevelRef,
        origin: [i32; 3],
        mob: &'static Mob,
        players: &[PlayerView],
        rng: &mut Rng,
    ) -> Option<Self> {
        let now = level.game_time(host)?;
        let mut kinds = HashMap::new();
        let mut flowers_checked = 0;
        for offset in OFFSETS.iter() {
            let flower = std::array::from_fn(|i| origin[i] + offset[i]);
            let Some(block) = level.block(host, flower) else {
                continue;
            };
            if !*kinds
                .entry(block)
                .or_insert_with(|| flower_kind(host, block))
                || level.block_property(host, flower, "half").as_deref() == Some("upper")
            {
                continue;
            }
            if flowers_checked == 6 {
                break;
            }
            flowers_checked += 1;
            let start = block_center(flower);
            if !site_allowed(host, level, mob, start, players) {
                continue;
            }
            let mut paths = Vec::new();
            for dx in -1..=1 {
                for dy in -1..=1 {
                    for dz in -1..=1 {
                        if [dx, dy, dz] == [0; 3] {
                            continue;
                        }
                        let end = block_center([flower[0] + dx, flower[1] + dy, flower[2] + dz]);
                        let side = if rng.int(2) == 0 { -0.2 } else { 0.2 };
                        let bend = start.lerp(end, 0.5)
                            + v3(-f64::from(dz) * side, 0.7, f64::from(dx) * side);
                        let path = Path { start, bend, end };
                        if path.clear(host, level) {
                            paths.push(path);
                        }
                    }
                }
            }
            if !paths.is_empty() {
                for i in (1..paths.len()).rev() {
                    paths.swap(i, rng.int((i + 1) as u32) as usize);
                }
                return Some(Self {
                    flower,
                    paths,
                    next_path: 0,
                    due: now + 1,
                });
            }
        }
        None
    }
}

struct Arrival {
    mob: &'static Mob,
    flower: [i32; 3],
    path: Path,
    duration: u8,
    due: i64,
    fallback: [f64; 3],
    pack: Option<String>,
}

struct Flight {
    path: Path,
    duration: u8,
    step: u8,
}

#[derive(Default)]
pub(crate) struct FlowerSpawns {
    pending: Vec<Arrival>,
    active: HashMap<u32, Flight>,
    pub(crate) returns: returning::Returns,
}

impl FlowerSpawns {
    pub(crate) fn is_empty(&self) -> bool {
        self.pending.is_empty() && self.active.is_empty() && !self.returns.watching()
    }

    pub(crate) fn queue(
        &mut self,
        site: &mut Site,
        mob: &'static Mob,
        fallback: [f64; 3],
        pack: Option<String>,
        rng: &mut Rng,
    ) -> [f64; 3] {
        let path = site.paths[site.next_path];
        self.pending.push(Arrival {
            mob,
            flower: site.flower,
            path,
            duration: (12 + rng.int(13)) as u8,
            due: site.due,
            fallback,
            pack,
        });
        site.due += 6 + i64::from(rng.int(11));
        site.next_path = (site.next_path + 1) % site.paths.len();
        path.start.array()
    }

    pub(crate) fn clear_queue(&mut self) {
        self.pending.clear();
    }

    pub(crate) fn release(
        &mut self,
        host: &mut dyn ServerHost,
        level: LevelRef,
        players: &[PlayerView],
        config: &Config,
    ) -> Vec<[f64; 3]> {
        let mut reserved = Vec::new();
        let Some(now) = level.game_time(host) else {
            return reserved;
        };
        if self.pending.is_empty() {
            return reserved;
        }
        let pacified = PACIFIED_ARRIVALS.get_existing(host.attachments(), Holder::Level)
            .ok().flatten().unwrap_or_default();
        let pacify = |host: &mut dyn ServerHost, arrival: &Arrival, id| {
            if matches!(arrival.mob.id, "fairy" | "woodland_fairy")
                && let Some(pack) = &arrival.pack
                && pacified.get(&format!("{}{pack}", crate::ai::PACK_TAG)).is_some_and(|&until| until > now)
                && let Some(entity) = host.entity(id)
            {
                entity.add_tag(host, "lunatic:flower_pacified");
            }
        };
        self.pending.retain(|arrival| {
            if config.rule(arrival.mob).is_none()
                || !players.iter().any(|player| {
                    player.game_mode != mod_api::GameMode::Spectator
                        && (V3::from_array(player.position) - arrival.path.start).length() < 64.0
                })
            {
                return false;
            }
            if now < arrival.due {
                reserved.push(arrival.path.start.array());
                return true;
            }
            let at = arrival.path.start;
            if level
                .block(host, arrival.flower)
                .is_some_and(|block| flower_kind(host, block))
                && site_allowed(host, level, arrival.mob, at, players)
                && arrival.path.clear(host, level)
                && let Some(id) = crate::summon_in_pack(
                    host,
                    level.dimension_id(),
                    arrival.mob,
                    at.array(),
                    arrival.pack.as_deref(),
                )
            {
                pacify(host, arrival, id);
                self.active.insert(
                    id,
                    Flight {
                        path: arrival.path,
                        duration: arrival.duration,
                        step: 0,
                    },
                );
                if let Some(entity) = host.entity(id) {
                    entity.set_no_gravity(host, true);
                }
                poof(host, level, at);
                level.play_sound(
                    host,
                    "minecraft:block.amethyst_cluster.place",
                    at.array(),
                    SoundSource::Neutral,
                    0.5,
                    1.3,
                );
                reserved.push(at.array());
            } else {
                let fallback = V3::from_array(arrival.fallback);
                if site_allowed(host, level, arrival.mob, fallback, players)
                    && clear_at(host, level, fallback)
                    && let Some(id) = crate::summon_in_pack(
                        host,
                        level.dimension_id(),
                        arrival.mob,
                        arrival.fallback,
                        arrival.pack.as_deref(),
                    )
                {
                    pacify(host, arrival, id);
                    reserved.push(arrival.fallback);
                }
            }
            false
        });
        reserved
    }

    pub(crate) fn prune(&mut self, host: &dyn ServerHost, level: LevelRef) {
        self.active.retain(|&id, _| {
            host.entity(id).is_some_and(|entity| {
                entity.level(host) == Some(level)
                    && host
                        .living(entity)
                        .and_then(|living| living.health(host))
                        .is_some_and(|hp| hp > 0.0)
            })
        });
    }

    pub(crate) fn velocity(
        &mut self,
        host: &dyn ServerHost,
        level: LevelRef,
        id: u32,
        position: V3,
    ) -> Option<V3> {
        let flight = self.active.get_mut(&id)?;
        flight.step += 1;
        let next = flight
            .path
            .at(f64::from(flight.step) / f64::from(flight.duration));
        let delta = next - position;
        let clear = delta.length() <= 0.6 && clear_step(host, level, position, next);
        if !clear || flight.step >= flight.duration {
            self.active.remove(&id);
        }
        Some(if clear { delta } else { V3::ZERO })
    }
}

pub(crate) fn clear_pacified_arrivals(host: &mut dyn ServerHost, packs: &std::collections::HashSet<String>) {
    if packs.is_empty() {
        return;
    }
    let store = host.attachments();
    if let Ok(Some(mut arrivals)) = PACIFIED_ARRIVALS.get_existing(store, Holder::Level) {
        arrivals.retain(|pack, _| !packs.contains(pack));
        let _ = PACIFIED_ARRIVALS.set(store, Holder::Level, arrivals);
    }
}

pub(crate) fn is_fairy(mob: &Mob) -> bool {
    mob.id == "fairy" || mob.id.ends_with("_fairy")
}

fn flower_kind(host: &dyn ServerHost, block: mod_api::BlockKey) -> bool {
    [
        "minecraft:flowers",
        "minecraft:small_flowers",
        "minecraft:tall_flowers",
        "c:flowers",
    ]
    .into_iter()
    .any(|tag| host.block_in_tag(block, tag) == Some(true))
}

fn block_center([x, y, z]: [i32; 3]) -> V3 {
    v3(f64::from(x) + 0.5, f64::from(y) + 0.1, f64::from(z) + 0.5)
}

pub(crate) fn clear_at(host: &dyn ServerHost, level: LevelRef, at: V3) -> bool {
    clear_step(host, level, at, at)
}

fn clear_step(host: &dyn ServerHost, level: LevelRef, from: V3, to: V3) -> bool {
    // All native fairies have the same 0.6 by 1.95 body.
    let bounds = [
        from.x.min(to.x) - 0.3,
        from.y.min(to.y),
        from.z.min(to.z) - 0.3,
        from.x.max(to.x) + 0.3,
        from.y.max(to.y) + 1.95,
        from.z.max(to.z) + 0.3,
    ];
    level.has_collisions(host, bounds) == Some(false)
        && [to.y, to.y + 1.94].into_iter().all(|y| {
            level
                .fluid_state(
                    host,
                    [to.x.floor() as i32, y.floor() as i32, to.z.floor() as i32],
                )
                .is_some_and(|fluid| fluid.amount == 0)
        })
}

fn site_allowed(
    host: &dyn ServerHost,
    level: LevelRef,
    mob: &Mob,
    origin: V3,
    players: &[PlayerView],
) -> bool {
    if players.iter().any(|player| {
        (V3::from_array(player.position) - origin).length() < MIN_PLAYER_SPAWN_DISTANCE
    }) {
        return false;
    }
    let at = origin.array().map(|axis| axis.floor() as i32);
    let Some(rule) = mob.spawn else { return false };
    let Some(biome) = level.biome_at(host, at) else {
        return false;
    };
    if !rule
        .biomes
        .contains(&biome.strip_prefix("minecraft:").unwrap_or(&biome))
    {
        return false;
    }
    !matches!(rule.light, Light::Fairy)
        || (crate::daytime(level.day_time(host).unwrap_or(0))
            && level.brightness(host, LightLayer::Sky, at).unwrap_or(0) > 7
            && !torch_near(host, level, origin, at))
}

fn torch_near(host: &dyn ServerHost, level: LevelRef, origin: V3, [x, y, z]: [i32; 3]) -> bool {
    let keys: Vec<_> = [
        "minecraft:torch",
        "minecraft:wall_torch",
        "minecraft:soul_torch",
        "minecraft:soul_wall_torch",
    ]
    .into_iter()
    .filter_map(|id| host.block_key(id))
    .collect();
    for dx in -TORCH_SPAWN_RADIUS..=TORCH_SPAWN_RADIUS {
        for dz in -TORCH_SPAWN_RADIUS..=TORCH_SPAWN_RADIUS {
            let vertical =
                (f64::from((TORCH_SPAWN_RADIUS * TORCH_SPAWN_RADIUS - dx * dx - dz * dz).max(0))
                    .sqrt()
                    .ceil() as i32
                    + 1)
                .min(TORCH_SPAWN_RADIUS);
            for dy in -vertical..=vertical {
                let at = [x + dx, y + dy, z + dz];
                if level
                    .block(host, at)
                    .is_some_and(|block| keys.contains(&block))
                    && (V3::from_array(at.map(|axis| f64::from(axis) + 0.5)) - origin).length()
                        <= f64::from(TORCH_SPAWN_RADIUS)
                {
                    return true;
                }
            }
        }
    }
    false
}
