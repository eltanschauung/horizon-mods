use std::{collections::HashMap, f64::consts::TAU, sync::OnceLock};

use mod_api::{
    AttachmentCodec, AttachmentError, AttachmentType, EntityRef, EntityUuid, Holder, LevelRef,
    ParticleKey, ParticleOptions, Registrar, ServerHost, SoundSource, Tag,
};

use crate::{
    mobs::Mob,
    vec::{Rng, V3, v3},
};

const REPLACEMENT_DELAY: i64 = 201;
const ORPHAN_GRACE: i64 = 240;
const ORBIT_TURN_TICKS: i64 = 20;
const ORBIT_SPEED: f64 = TAU / 96.0;

#[derive(Clone, Copy)]
struct Orbit {
    phase: f64,
    direction: f64,
    speed: f64,
    reverse_at: i64,
}

impl Orbit {
    fn new(uuid: u128, now: i64) -> Self {
        Self {
            phase: f64::from(uuid as u8) / 256.0 * TAU,
            direction: 1.0,
            speed: 1.0,
            reverse_at: next_reversal(uuid, now),
        }
    }

    fn advance(&mut self, uuid: u128, now: i64) {
        let remaining = (self.reverse_at - now).clamp(0, ORBIT_TURN_TICKS) as f64;
        let ease = remaining / ORBIT_TURN_TICKS as f64;
        self.speed = (self.speed + 1.0 / ORBIT_TURN_TICKS as f64).min(ease);
        self.phase = (self.phase + ORBIT_SPEED * self.speed * self.direction).rem_euclid(TAU);
        if now >= self.reverse_at {
            self.direction = -self.direction;
            self.reverse_at = next_reversal(uuid, now);
        }
    }
}

fn next_reversal(uuid: u128, now: i64) -> i64 {
    let mut rng = Rng::new(uuid as u64 ^ (uuid >> 64) as u64 ^ now as u64);
    now + 100 + i64::from(rng.int(141))
}

static ORBIT: AttachmentType<Option<Orbit>> = AttachmentType {
    namespace: "thmobs_native",
    name: "familiar_orbit",
    default: Default::default,
    sync: false,
    copy_on_death: false,
    codec: None,
};

#[derive(Clone, Copy, Default, PartialEq)]
struct Slot {
    familiar: Option<u128>,
    // Also serves as a grace deadline if a saved familiar temporarily unloads.
    due: Option<i64>,
}

#[derive(Clone, Copy)]
struct Link {
    owner: u128,
    orphaned_at: Option<i64>,
}

static SLOTS: AttachmentType<[Slot; 2]> = AttachmentType {
    namespace: "thmobs_native",
    name: "sunflower_familiars",
    default: Default::default,
    sync: false,
    copy_on_death: false,
    codec: Some(AttachmentCodec {
        encode: |slots| {
            let mut values = Vec::with_capacity(6);
            for slot in slots {
                values.extend(encode_record(slot.familiar.unwrap_or(0), slot.due));
            }
            Ok([("slots".into(), Tag::LongArray(values))].into())
        },
        decode: |tag| {
            let Some(Tag::LongArray(values)) = tag.get(&"slots".into()) else {
                return Err(AttachmentError::Decode);
            };
            let &[a, b, c, d, e, f] = values.as_slice() else {
                return Err(AttachmentError::Decode);
            };
            Ok([[a, b, c], [d, e, f]].map(|record| {
                let (uuid, due) = decode_record(record);
                Slot {
                    familiar: (uuid != 0).then_some(uuid),
                    due,
                }
            }))
        },
    }),
};

static OWNER: AttachmentType<Link> = AttachmentType {
    namespace: "thmobs_native",
    name: "familiar_owner",
    default: || Link {
        owner: 0,
        orphaned_at: None,
    },
    sync: false,
    copy_on_death: false,
    codec: Some(AttachmentCodec {
        encode: |link| {
            Ok([(
                "owner".into(),
                Tag::LongArray(encode_record(link.owner, link.orphaned_at).into()),
            )]
            .into())
        },
        decode: |tag| {
            let Some(Tag::LongArray(values)) = tag.get(&"owner".into()) else {
                return Err(AttachmentError::Decode);
            };
            let (owner, orphaned_at) = decode_record(
                values
                    .as_slice()
                    .try_into()
                    .map_err(|_| AttachmentError::Decode)?,
            );
            Ok(Link { owner, orphaned_at })
        },
    }),
};

fn encode_record(uuid: u128, tick: Option<i64>) -> [i64; 3] {
    [(uuid >> 64) as i64, uuid as i64, tick.unwrap_or(-1)]
}

fn decode_record([hi, lo, tick]: [i64; 3]) -> (u128, Option<i64>) {
    (
        u128::from(hi as u64) << 64 | u128::from(lo as u64),
        (tick >= 0).then_some(tick),
    )
}

static POOF: OnceLock<ParticleKey> = OnceLock::new();

pub(crate) fn register(registrar: &mut dyn Registrar) {
    let _ = POOF.set(registrar.particle_key("minecraft:poof"));
}

pub(crate) fn companions(host: &mut dyn ServerHost, level: LevelRef, fairy: u32) -> Vec<u32> {
    SLOTS.get_existing(host, Holder::Entity(fairy))
        .ok()
        .flatten()
        .into_iter()
        .flatten()
        .filter_map(|slot| host.entity_by_uuid(EntityUuid(slot.familiar?)))
        .filter(|entity| entity.level(host) == Some(level) && alive(host, *entity))
        .map(|entity| entity.id())
        .collect()
}

pub(crate) fn tick(host: &mut dyn ServerHost, level: LevelRef, mobs: &[(u32, &Mob)], returns: &crate::flower_spawn::Returns) {
    let Some(now) = level.game_time(host) else {
        return;
    };
    for &(id, spec) in mobs {
        if spec.id == "sunflower_fairy" && !returns.is_returning(id)
            && let Some(fairy) = host.entity(id)
        {
            update_fairy(host, level, fairy, now);
        }
    }
    for &(id, spec) in mobs {
        if spec.id == "familiar"
            && let Some(familiar) = host.entity(id)
        {
            check_owner(host, familiar, now);
        }
    }
}

/// A familiar passes its current enemy to its sunflower fairy. Take the
/// snapshot before combat ticks so the result is independent of entity order.
pub(crate) fn alerts(
    host: &mut dyn ServerHost,
    level: LevelRef,
    mobs: &[(u32, &Mob)],
) -> HashMap<u32, u32> {
    mobs.iter()
        .filter_map(|&(id, spec)| {
            if spec.id != "sunflower_fairy" {
                return None;
            }
            let at = V3::from_array(host.entity(id)?.position(host)?);
            let slots = SLOTS
                .get_existing(host, Holder::Entity(id))
                .ok()
                .flatten()?;
            let (_, target) = slots
                .iter()
                .filter_map(|slot| {
                    let familiar = host.entity_by_uuid(EntityUuid(slot.familiar?))?;
                    if familiar.level(host) != Some(level) || !alive(host, familiar) {
                        return None;
                    }
                    let target = host.mob(familiar)?.target(host)?;
                    let distance = (V3::from_array(target.entity().position(host)?) - at).length();
                    Some((distance, target.entity().id()))
                })
                .min_by(|a, b| a.0.total_cmp(&b.0))?;
            Some((id, target))
        })
        .collect()
}

fn update_fairy(host: &mut dyn ServerHost, level: LevelRef, fairy: EntityRef, now: i64) {
    if !alive(host, fairy) {
        return;
    }
    let (Some(uuid), Some(at)) = (fairy.uuid(host), fairy.position(host)) else {
        return;
    };
    let holder = Holder::Entity(fairy.id());
    let Ok(saved) = SLOTS.get_existing(host, holder) else {
        return;
    };
    let mut slots = saved.unwrap_or_else(|| {
        let mut rng = Rng::new((uuid >> 64) as u64 ^ uuid as u64);
        let bonus = (rng.int(5) == 0).then(|| now + 60 + i64::from(rng.int(61)));
        [
            Slot {
                familiar: None,
                due: Some(now),
            },
            Slot {
                familiar: None,
                due: bonus,
            },
        ]
    });

    let center = V3::from_array(at) + v3(0.0, 0.9, 0.0);
    let mut orbit = ORBIT
        .get_existing(host, holder)
        .ok()
        .flatten()
        .flatten()
        .unwrap_or_else(|| Orbit::new(uuid, now));
    orbit.advance(uuid, now);
    let _ = ORBIT.set(host, holder, Some(orbit));
    for (index, slot) in slots.iter_mut().enumerate() {
        let angle = orbit.phase + index as f64 * TAU / 2.0;
        let target = orbit_point(center, angle);
        if let Some(familiar) = slot
            .familiar
            .and_then(|id| host.entity_by_uuid(EntityUuid(id)))
            && alive(host, familiar)
        {
            if familiar.level(host) == Some(level)
                && host
                    .mob(familiar)
                    .is_some_and(|mob| mob.target(host).is_none())
            {
                follow_orbit(host, level, familiar, target);
            }
            slot.due = None;
            continue;
        }
        if slot.familiar.is_some() && slot.due.is_none() {
            slot.due = Some(now + REPLACEMENT_DELAY);
        }
        if slot.due.is_some_and(|due| now >= due) {
            let placement = [0.0, TAU / 4.0, TAU / 2.0, -TAU / 4.0]
                .into_iter()
                .map(|offset| orbit_point(center, angle + offset))
                .find(|point| {
                    level.line_of_sight(host, center.array(), point.array()) == Some(true)
                });
            let summoned = placement.and_then(|at| summon(host, level, at, uuid));
            if let Some(familiar) = summoned {
                *slot = Slot {
                    familiar: Some(familiar),
                    due: None,
                };
            } else {
                slot.due = Some(now + 20);
            }
        }
    }
    if saved != Some(slots) {
        let _ = SLOTS.set(host, holder, slots);
    }
}

fn alive(host: &dyn ServerHost, entity: EntityRef) -> bool {
    host.living(entity)
        .and_then(|living| living.health(host))
        .is_some_and(|hp| hp > 0.0)
}

fn orbit_point(center: V3, angle: f64) -> V3 {
    let (sin, cos) = angle.sin_cos();
    center + v3(2.5 * cos, 0.2 * sin, 2.5 * sin)
}

fn follow_orbit(host: &mut dyn ServerHost, level: LevelRef, familiar: EntityRef, target: V3) {
    let Some(at) = familiar.position(host) else {
        return;
    };
    let at = V3::from_array(at);
    let delta = target - at;
    let velocity = delta * (0.65_f64.min(0.55 / delta.length().max(0.001)));
    let safe = crate::ai::flight::safe_velocity(host, level, familiar, at, velocity);
    familiar.set_velocity(host, safe.array());
    if safe.x.hypot(safe.z) > 0.03 {
        familiar.set_rotation(host, crate::vec::yaw_of(-safe.x, safe.z), 0.0);
    }
}

fn summon(host: &mut dyn ServerHost, level: LevelRef, at: V3, owner: u128) -> Option<u128> {
    let spec = crate::mobs::by_kind("thmobs:familiar")?;
    let familiar_id = crate::summon(host, level.dimension_id(), spec, at.array())?;
    let familiar = host.entity(familiar_id)?;
    let link = Link {
        owner,
        orphaned_at: None,
    };
    let uuid = familiar
        .uuid(host)
        .filter(|_| OWNER.set(host, Holder::Entity(familiar_id), link).is_ok());
    if uuid.is_none() {
        familiar.discard(host);
        return None;
    }
    let at = (at + v3(0.0, 0.5, 0.0)).array();
    if let Some(&kind) = POOF.get() {
        level.send_particles(
            host,
            &ParticleOptions::simple(kind),
            None,
            at,
            [0.25; 3],
            0.02,
            12,
        );
    }
    level.play_sound(
        host,
        "minecraft:entity.illusioner.cast_spell",
        at,
        SoundSource::Hostile,
        0.55,
        1.35,
    );
    uuid
}

fn check_owner(host: &mut dyn ServerHost, familiar: EntityRef, now: i64) {
    let holder = Holder::Entity(familiar.id());
    let Ok(Some(mut link)) = OWNER.get_existing(host, holder) else {
        return;
    };
    if let Some(owner) = host.entity_by_uuid(EntityUuid(link.owner)) {
        let assigned = SLOTS
            .get_existing(host, Holder::Entity(owner.id()))
            .ok()
            .flatten()
            .zip(familiar.uuid(host))
            .is_some_and(|(slots, uuid)| slots.iter().any(|slot| slot.familiar == Some(uuid)));
        if !assigned || !alive(host, owner) {
            familiar.discard(host);
        } else if link.orphaned_at.take().is_some() {
            let _ = OWNER.set(host, holder, link);
        }
    } else {
        familiar.set_velocity(host, [0.0; 3]);
        match link.orphaned_at {
            Some(since) if now - since >= ORPHAN_GRACE => {
                familiar.discard(host);
            }
            None => {
                link.orphaned_at = Some(now);
                let _ = OWNER.set(host, holder, link);
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn orbit_brakes_to_zero_before_accelerating_in_reverse() {
        let mut orbit = Orbit::new(123, 0);
        let reversal = orbit.reverse_at;
        orbit.advance(123, reversal - 20);
        assert_eq!(orbit.speed, 1.0);
        orbit.advance(123, reversal - 10);
        assert_eq!(orbit.speed, 0.5);
        orbit.advance(123, reversal);
        assert_eq!(orbit.speed, 0.0);
        assert_eq!(orbit.direction, -1.0);
        let stopped_at = orbit.phase;
        orbit.advance(123, reversal + 1);
        assert_eq!(orbit.speed, 0.05);
        let reversed = (stopped_at - orbit.phase).rem_euclid(TAU);
        assert!(reversed > 0.0 && reversed < ORBIT_SPEED);
    }
}
