use mod_api::{ClipBlock, ClipFluid, EntityRef, Host, LevelRef};

use super::MobFrame;
use crate::mobs::Mob;
use crate::spatial::{Grid, swept};
use crate::vec::{Rng, V3, v3};

pub(super) const IDLE_SPEED: f64 = 0.16;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum FlockKind {
    Fairy,
    Phantom,
}

pub(super) fn flock_kind(spec: &Mob) -> Option<FlockKind> {
    if spec.id == "fairy" || spec.id.ends_with("_fairy") {
        Some(FlockKind::Fairy)
    } else if spec.id == "phantom" {
        Some(FlockKind::Phantom)
    } else {
        None
    }
}

#[derive(Default)]
pub(super) struct Flock {
    grid: Grid,
    members: Vec<(u32, FlockKind, V3)>,
}

impl Flock {
    pub(super) fn insert(&mut self, id: u32, kind: FlockKind, at: V3) {
        self.grid.insert([at.array(); 2]);
        self.members.push((id, kind, at));
    }

    pub(super) fn nearest(
        &self,
        member: &MobFrame,
        kind: FlockKind,
        scratch: &mut Vec<usize>,
    ) -> Option<(u32, V3, f64)> {
        let at = member.position.array();
        self.grid
            .query(swept(at, at, 8.0), scratch)
            .iter()
            .map(|&index| self.members[index])
            .filter(|&(id, other, _)| id != member.id && kind == other)
            .map(|(id, _, at)| (id, at, (at - member.position).length()))
            .filter(|&(_, _, distance)| distance <= 8.0)
            .min_by(|a, b| a.2.total_cmp(&b.2).then(a.0.cmp(&b.0)))
    }
}

#[derive(Clone, Debug, Default)]
pub(super) struct Flight {
    home: Option<V3>,
    destination: Option<V3>,
    interest: Option<V3>,
    rethink: i32,
    dash: i32,
    dash_direction: V3,
    dash_cooldown: i32,
}

impl Flight {
    pub(super) fn idle(
        &mut self,
        host: &dyn Host,
        level: LevelRef,
        mob: &mut MobFrame,
        kind: Option<FlockKind>,
        neighbor: Option<(u32, V3, f64)>,
        rng: &mut Rng,
    ) {
        self.rethink -= 1;
        let home = *self.home.get_or_insert_with(|| {
            let hover = mob.position + v3(0.0, 1.2, 0.0);
            if clear_path(host, level, mob.entity, mob.position, hover) {
                hover
            } else {
                mob.position
            }
        });
        let orbit = neighbor
            .filter(|&(_, at, _)| kind == Some(FlockKind::Phantom) && (at - home).length() < 12.0);
        let (target, look) = if let Some((id, at, _)) = orbit {
            let center = at.lerp(mob.position, 0.5);
            let tick = level.game_time(host).unwrap_or_default();
            let angle = (tick as f64) * 0.065
                + if mob.id < id {
                    0.0
                } else {
                    std::f64::consts::PI
                };
            let (sin, cos) = angle.sin_cos();
            (center + v3(cos * 1.9, 0.25 * sin, sin * 1.9), Some(at))
        } else {
            if self.rethink <= 0 {
                self.rethink = 55 + rng.int(85) as i32;
                let interest = (kind == Some(FlockKind::Fairy))
                    .then(|| find_interest(host, level, mob, rng))
                    .flatten()
                    .filter(|(point, _)| (*point - home).length() < 12.0);
                self.interest = interest.map(|(_, interest)| interest);
                self.destination = interest.map(|(point, _)| point).or_else(|| {
                    (0..5).find_map(|_| {
                        let point = home
                            + v3(
                                random_offset(rng, 6.0),
                                random_offset(rng, 1.3),
                                random_offset(rng, 6.0),
                            );
                        clear_path(host, level, mob.entity, mob.position, point).then_some(point)
                    })
                });
            }
            (self.destination.unwrap_or(mob.position), self.interest)
        };
        let bob = (f64::from(mob.age) * 0.11 + f64::from(mob.id)).sin() * 0.14;
        let desired = limited((target + v3(0.0, bob, 0.0) - mob.position) * 0.22, IDLE_SPEED);
        mob.velocity = mob.velocity.lerp(desired, 0.4);
        let facing = look.map_or(desired, |at| {
            at - (mob.position + v3(0.0, mob.eye_height, 0.0))
        });
        if facing.length() > 0.025 {
            mob.yaw = crate::vec::yaw_of(-facing.x, facing.z);
            mob.head_pitch = -crate::vec::pitch_of(facing.x, facing.y, facing.z);
        }
    }

    pub(super) fn rethink_soon(&mut self) {
        self.rethink = 0;
    }

    pub(super) fn combat(&mut self) {
        self.home = None;
        self.rethink = 0;
    }

    pub(super) fn spread(
        &mut self,
        mob: &mut MobFrame,
        neighbor: Option<(u32, V3, f64)>,
        rng: &mut Rng,
        kind: FlockKind,
    ) {
        self.dash_cooldown = (self.dash_cooldown - 1).max(0);
        if let Some((id, at, distance)) = neighbor {
            let away = v3(mob.position.x - at.x, 0.0, mob.position.z - at.z);
            let offset = if away.length() < 0.05 {
                let angle = f64::from(mob.id.min(id)) * 2.39996;
                v3(angle.cos(), 0.0, angle.sin()) * if mob.id < id { 1.0 } else { -1.0 }
            } else {
                away.normalize()
            };
            if distance < 2.25 {
                mob.velocity = mob.velocity + offset * ((2.25 - distance) * 0.055);
            }
            if self.dash_cooldown == 0
                && (distance < 1.4 || (mob.target.is_some() && distance < 5.5 && rng.int(100) == 0))
            {
                let side = if rng.int(2) == 0 { -1.0 } else { 1.0 };
                let tangent = v3(-offset.z, 0.0, offset.x) * side;
                self.dash_direction = (tangent * 0.85 + offset * 0.55).normalize();
                self.dash = 9;
                let cooldown = 48 + rng.int(72) as i32;
                self.dash_cooldown = if kind == FlockKind::Phantom {
                    cooldown * i32::from(super::phantom::MANEUVER_INTERVAL_MULTIPLIER)
                } else {
                    cooldown
                };
            }
        }
        if self.dash > 0 {
            mob.velocity = mob.velocity + self.dash_direction * (0.025 * f64::from(self.dash));
            self.dash -= 1;
        }
    }
}

fn random_offset(rng: &mut Rng, radius: f64) -> f64 {
    (f64::from(rng.float()) * 2.0 - 1.0) * radius
}

fn find_interest(
    host: &dyn Host,
    level: LevelRef,
    mob: &MobFrame,
    rng: &mut Rng,
) -> Option<(V3, V3)> {
    let eye = mob.position + v3(0.0, mob.eye_height, 0.0);
    for _ in 0..10 {
        let direction =
            crate::vec::vec_from_angle(rng.float() * 360.0, rng.float() * 80.0 - 22.0, 1.0);
        let Some(hit) = level
            .clip(
                host,
                eye.array(),
                (eye + direction * 8.0).array(),
                ClipBlock::Outline,
                ClipFluid::None,
            )
            .filter(|hit| !hit.miss)
        else {
            continue;
        };
        let at = V3::from_array(hit.location);
        let Some(block) = level.block(host, hit.block) else {
            continue;
        };
        let id = block.id(host);
        let interesting = [
            "minecraft:leaves",
            "minecraft:logs",
            "minecraft:saplings",
            "minecraft:flowers",
            "c:mushrooms",
        ]
        .into_iter()
        .any(|tag| host.block_in_tag(block, tag) == Some(true))
            || id.contains("mushroom")
            || id.ends_with("_fungus");
        if interesting {
            let point = at - direction * 1.7 - v3(0.0, mob.eye_height * 0.6, 0.0);
            if clear_path(host, level, mob.entity, mob.position, point) {
                return Some((point, at));
            }
        }
    }
    None
}

pub(super) fn limited(vector: V3, max: f64) -> V3 {
    vector * (max / vector.length().max(max))
}

fn clear_path(host: &dyn Host, level: LevelRef, entity: EntityRef, from: V3, to: V3) -> bool {
    let Some([min, max]) = entity.bounding_box(host) else {
        return false;
    };
    let delta = (to - from).array();
    let bounds = std::array::from_fn(|axis| {
        if axis < 3 {
            min[axis] + delta[axis].min(0.0) + 0.001
        } else {
            max[axis - 3] + delta[axis - 3].max(0.0) - 0.001
        }
    });
    level.has_collisions(host, bounds) == Some(false)
}

// Matches the Hell Raven's registered 0.6 by 1.95 body.
pub(crate) fn raven_spawn_clear(host: &dyn Host, level: LevelRef, [x, y, z]: [f64; 3]) -> bool {
    level.has_collisions(host, [x - 0.299, y + 0.001, z - 0.299,
        x + 0.299, y + 1.949, z + 0.299]) == Some(false)
}

pub(super) fn raven_escape(host: &dyn Host, level: LevelRef, entity: EntityRef, at: V3) -> Option<V3> {
    let [min, max] = entity.bounding_box(host)?;
    let blocked = |offset: V3| {
        let [dx, dy, dz] = offset.array();
        level.has_collisions(host, [min[0] + dx + 0.001, min[1] + dy + 0.001,
            min[2] + dz + 0.001, max[0] + dx - 0.001, max[1] + dy - 0.001,
            max[2] + dz - 0.001])
    };
    // A sweep cannot start inside a block. Only relocate a genuinely embedded raven.
    if blocked(V3::ZERO) != Some(true) {
        return None;
    }
    for distance in [0.25, 0.5, 0.75, 1.0] {
        for axis in [v3(0.0, 1.0, 0.0), v3(1.0, 0.0, 0.0), v3(-1.0, 0.0, 0.0),
            v3(0.0, 0.0, 1.0), v3(0.0, 0.0, -1.0), v3(0.0, -1.0, 0.0)]
        {
            let offset = axis * distance;
            if blocked(offset) == Some(false) {
                return Some(at + offset);
            }
        }
    }
    None
}

pub(super) fn raven_detour(
    host: &dyn Host, level: LevelRef, entity: EntityRef, at: V3, wanted: V3,
) -> Option<V3> {
    let forward = v3(wanted.x, 0.0, wanted.z).normalize();
    let side = v3(-forward.z, 0.0, forward.x);
    [side, -side, -forward, v3(0.0, 1.0, 0.0), v3(0.0, -1.0, 0.0)]
        .into_iter()
        .find(|&heading| clear_path(host, level, entity, at, at + heading * 0.9))
}

/// Brake before hitting a floor or wall. Try sliding along a free axis.
pub(crate) fn safe_velocity(
    host: &dyn Host,
    level: LevelRef,
    entity: EntityRef,
    at: V3,
    velocity: V3,
) -> V3 {
    avoid_collision(velocity, |step| {
        clear_path(host, level, entity, at, at + step * 1.8)
    })
}

fn avoid_collision(velocity: V3, clear: impl Fn(V3) -> bool) -> V3 {
    let velocity = v3(velocity.x, velocity.y.clamp(-0.22, 0.32), velocity.z);
    if velocity.length() < 0.005 || clear(velocity) {
        return velocity;
    }

    let y = velocity.y.max(0.0);
    for step in [
        v3(velocity.x, y, velocity.z),
        v3(velocity.x, y, 0.0),
        v3(0.0, y, velocity.z),
        v3(0.0, 0.12, 0.0),
    ] {
        if step.length() > 0.005 && clear(step) {
            return step;
        }
    }
    V3::ZERO
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn brakes_a_dive_and_keeps_clear_horizontal_motion() {
        let velocity = v3(0.24, -1.0, 0.0);
        assert_eq!(avoid_collision(velocity, |_| true), v3(0.24, -0.22, 0.0));
        assert_eq!(
            avoid_collision(velocity, |step| step.y >= 0.0),
            v3(0.24, 0.0, 0.0)
        );
    }

    #[test]
    fn slides_along_a_wall_or_stops_when_boxed_in() {
        let velocity = v3(0.2, 0.0, 0.2);
        assert_eq!(
            avoid_collision(velocity, |step| step.x == 0.0),
            v3(0.0, 0.0, 0.2)
        );
        assert_eq!(avoid_collision(velocity, |_| false), V3::ZERO);
    }
}
