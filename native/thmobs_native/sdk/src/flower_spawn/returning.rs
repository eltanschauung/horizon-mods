use std::{
    collections::{HashMap, VecDeque},
    sync::LazyLock,
};

use mod_api::{LevelRef, ServerHost, SoundSource};

use super::{Path, block_center, clear_step, flower_kind, offsets, poof};
use crate::{
    ai::PACK_TAG,
    mobs::Mob,
    vec::{Rng, V3, v3},
};

const RADIUS: i32 = 16;
const BLOCKS_PER_TICK: usize = 768;
const APPROACH_SPEED: f64 = 0.16;
const RETURN_LIMIT: i64 = 300;

// Round the scan outward, then measure from the fairy to each flower center.
static OFFSETS: LazyLock<Vec<[i32; 3]>> = LazyLock::new(|| offsets(RADIUS + 2));

#[derive(Default)]
pub(crate) struct Returns {
    day: Option<bool>,
    searches: VecDeque<Search>,
    returning: HashMap<u32, Return>,
}

struct Search {
    members: Vec<u32>,
    anchor: usize,
    offset: usize,
    origin: Option<V3>,
}

struct Return {
    flower: [i32; 3],
    expires: i64,
    range: f64,
    delay: i64,
    predecessor: Option<u32>,
    phase: Phase,
}

enum Phase {
    Approach,
    Wait(i64),
    Hop { path: Path, step: u8 },
}

pub(crate) enum Motion {
    Fly { velocity: V3, look: V3 },
    Disappear,
}

fn alive(host: &dyn ServerHost, id: u32) -> bool {
    host.entity(id)
        .and_then(|entity| host.living(entity))
        .and_then(|living| living.health(host))
        .is_some_and(|hp| hp > 0.0)
}

impl Returns {
    pub(crate) fn is_returning(&self, id: u32) -> bool {
        self.returning.contains_key(&id)
    }

    pub(crate) fn watching(&self) -> bool {
        self.day.is_some()
    }

    pub(crate) fn tick(&mut self, host: &mut dyn ServerHost, level: LevelRef, mobs: &[(u32, &Mob)]) {
        if level.dimension_id() != "minecraft:overworld" {
            return;
        }
        let (Some(time), Some(now)) = (level.day_time(host), level.game_time(host)) else {
            return;
        };
        let day = crate::daytime(time);
        if self.day.replace(day) == Some(true) && !day {
            self.begin(host, mobs);
        }
        if day {
            self.searches.clear();
            self.returning.clear();
            return;
        }
        self.returning.retain(|&id, state| {
            now < state.expires
                && host.entity(id).and_then(|entity| entity.level(host)) == Some(level)
                && alive(host, id)
        });

        let mut budget = BLOCKS_PER_TICK;
        let mut kinds = HashMap::new();
        while budget > 0 {
            let Some(search) = self.searches.front_mut() else {
                break;
            };
            let Some(&id) = search.members.get(search.anchor) else {
                self.searches.pop_front();
                continue;
            };
            if search.origin.is_none() {
                search.origin = host
                    .entity(id)
                    .filter(|_| alive(host, id))
                    .and_then(|entity| entity.position(host))
                    .map(V3::from_array);
            }
            let Some(origin) = search.origin else {
                search.anchor += 1;
                continue;
            };
            let Some(offset) = OFFSETS.get(search.offset) else {
                search.anchor += 1;
                search.offset = 0;
                search.origin = None;
                continue;
            };
            search.offset += 1;
            budget -= 1;
            let center = origin.array().map(|axis| axis.floor() as i32);
            let flower = std::array::from_fn(|i| center[i] + offset[i]);
            if (block_center(flower) - origin).length() > f64::from(RADIUS) {
                continue;
            }
            let Some(block) = level.block(host, flower) else {
                continue;
            };
            if !*kinds
                .entry(block)
                .or_insert_with(|| flower_kind(host, block))
                || level.block_property(host, flower, "half").as_deref() == Some("upper")
                || !clear_step(host, level, block_center(flower), block_center(flower))
            {
                continue;
            }

            let search = self.searches.pop_front().expect("active flower search");
            for id in search.members {
                let mut predecessor = None;
                // Companions use slot order and enter the same flower before their owner.
                for member in crate::familiars::companions(host, level, id)
                    .into_iter()
                    .chain([id])
                {
                    let mut rng = Rng::new((now as u64).rotate_left(32) ^ u64::from(member));
                    self.returning.insert(
                        member,
                        Return {
                            flower,
                            expires: now + RETURN_LIMIT,
                            range: 2.0 + 2.0 * f64::from(rng.float()),
                            delay: 8 + i64::from(rng.int(13)),
                            predecessor,
                            phase: Phase::Approach,
                        },
                    );
                    predecessor = Some(member);
                }
            }
        }
    }

    fn begin(&mut self, host: &dyn ServerHost, mobs: &[(u32, &Mob)]) {
        let mut groups = HashMap::<String, Vec<u32>>::new();
        for &(id, mob) in mobs {
            if !super::is_fairy(mob) || !alive(host, id) {
                continue;
            }
            let pack = host
                .entity(id)
                .and_then(|entity| entity.tags(host))
                .and_then(|tags| tags.into_iter().find(|tag| tag.starts_with(PACK_TAG)));
            groups
                .entry(pack.unwrap_or_else(|| id.to_string()))
                .or_default()
                .push(id);
        }
        let mut groups: Vec<_> = groups.into_values().collect();
        groups.sort_unstable_by_key(|members| members[0]);
        self.searches = groups
            .into_iter()
            .map(|members| Search {
                members,
                anchor: 0,
                offset: 0,
                origin: None,
            })
            .collect();
    }

    pub(crate) fn motion(
        &mut self,
        host: &mut dyn ServerHost,
        level: LevelRef,
        id: u32,
        at: V3,
    ) -> Option<Motion> {
        let waiting = self.returning.get(&id)?.predecessor
            .is_some_and(|previous| self.is_returning(previous));
        let state = self.returning.get_mut(&id)?;
        let motion = state.advance(host, level, at, waiting);
        if !matches!(motion, Some(Motion::Fly { .. })) {
            self.returning.remove(&id);
        }
        motion
    }
}

impl Return {
    fn advance(&mut self, host: &mut dyn ServerHost, level: LevelRef, at: V3, waiting: bool) -> Option<Motion> {
        if !level
            .block(host, self.flower)
            .is_some_and(|block| flower_kind(host, block))
        {
            return None;
        }
        let now = level.game_time(host)?;
        let flower = block_center(self.flower);
        let delta = flower - at;
        let distance = delta.length();
        let look = delta - v3(0.0, 1.1, 0.0);
        let fly = |velocity| Some(Motion::Fly { velocity, look });

        match self.phase {
            Phase::Approach => {
                if distance <= self.range && hop(at, flower, host, level).is_some() {
                    self.phase = Phase::Wait(now + self.delay);
                    return fly(V3::ZERO);
                }
                let ahead = delta * (APPROACH_SPEED / distance.max(APPROACH_SPEED));
                let side = v3(-ahead.z, 0.0, ahead.x);
                let movement = [
                    ahead,
                    ahead + v3(0.0, 0.13, 0.0),
                    ahead + side,
                    ahead - side,
                ]
                .into_iter()
                .find(|step| clear_step(host, level, at, at + *step))
                .unwrap_or(V3::ZERO);
                fly(movement)
            }
            Phase::Wait(until) if waiting || now < until => fly(V3::ZERO),
            Phase::Wait(_) => {
                let Some(path) = hop(at, flower, host, level) else {
                    self.phase = Phase::Approach;
                    return fly(V3::ZERO);
                };
                self.phase = Phase::Hop { path, step: 1 };
                fly(path.at(1.0 / 14.0) - at)
            }
            Phase::Hop { path, step } => {
                if distance <= 0.22 {
                    poof(host, level, flower);
                    level.play_sound(
                        host,
                        "minecraft:entity.item.pickup",
                        flower.array(),
                        SoundSource::Neutral,
                        0.45,
                        1.45,
                    );
                    return Some(Motion::Disappear);
                }
                let step = (step + 1).min(14);
                let next = path.at(f64::from(step) / 14.0);
                let velocity = next - at;
                if velocity.length() > 0.6 || !clear_step(host, level, at, next) {
                    return None;
                }
                self.phase = Phase::Hop { path, step };
                fly(velocity)
            }
        }
    }
}

fn hop(at: V3, end: V3, host: &dyn ServerHost, level: LevelRef) -> Option<Path> {
    [0.8, 0.35]
        .into_iter()
        .map(|height| Path {
            start: at,
            bend: at.lerp(end, 0.5) + v3(0.0, height, 0.0),
            end,
        })
        .find(|path| path.clear(host, level))
}
