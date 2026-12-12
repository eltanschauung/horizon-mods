use mod_api::{LevelRef, ServerHost};

use super::{FIRED, Foe, MobFrame, flight};
use crate::shot::{self, Shot, form};
use crate::vec::{Rng, V3, pitch_of, v3, vec_from_angle, yaw_of};

const SHOT_SPEED: f64 = 0.38;
const ADVANCE: f64 = flight::IDLE_SPEED;
pub(super) const MANEUVER_INTERVAL_MULTIPLIER: u16 = 4;
const BURST_RANGE: f64 = 10.0;

#[derive(Clone, Copy, Debug)]
enum Volley {
    Focus,
    Fan,
    Recoil,
}

#[derive(Clone, Copy, Debug)]
struct Burst {
    kind: Volley,
    remaining: u8,
    wait: u8,
}

#[derive(Clone, Debug, Default)]
pub(super) struct Combat {
    foe: Option<u32>,
    last_center: Option<V3>,
    heading: f64,
    reposition: u8,
    dodge_wait: u16,
    impulse: V3,
    impulse_ticks: u8,
    cooldown: u8,
    burst: Option<Burst>,
}

impl Combat {
    pub(super) fn clear(&mut self) {
        if self.foe.is_some() {
            *self = Self::default();
        }
    }

    pub(super) fn tick(
        &mut self,
        host: &mut dyn ServerHost,
        level: LevelRef,
        mob: &mut MobFrame,
        foe: &Foe,
        visible: bool,
        rng: &mut Rng,
    ) {
        if self.foe != Some(foe.id) {
            *self = Self {
                foe: Some(foe.id),
                heading: if foe.id.is_multiple_of(2) { 1.0 } else { -1.0 },
                cooldown: (5 + rng.int(13)) as u8,
                dodge_wait: (24 + rng.int(30)) as u16 * MANEUVER_INTERVAL_MULTIPLIER,
                ..Self::default()
            };
        }
        let center = v3(foe.at.x, foe.middle, foe.at.z);
        let velocity = self.last_center
            .map(|previous| center - previous)
            .filter(|step| step.length() < 1.0)
            .unwrap_or(foe.velocity);
        self.last_center = Some(center);
        let from = mob.position + v3(0.0, mob.eye_height * 0.55, 0.0);
        let aim = aim_direction(from, center, velocity);
        mob.yaw = yaw_of(-aim.x, aim.z);
        mob.head_pitch = -pitch_of(aim.x, aim.y, aim.z);
        let away = unit(v3(from.x - center.x, 0.0, from.z - center.z),
            vec_from_angle((f64::from(mob.id) * 137.5 % 360.0) as f32, 0.0, 1.0));
        self.step_volley(host, level, mob, from, aim, away, visible && (center - from).length() <= BURST_RANGE, rng);

        self.dodge_wait = self.dodge_wait.saturating_sub(1);
        self.reposition = self.reposition.saturating_sub(1);
        let tangent = || v3(-away.z, 0.0, away.x) * self.heading;
        if self.impulse_ticks == 0 && self.dodge_wait == 0 {
            let sideways = tangent();
            self.impulse = unit(sideways + away * 0.32 + v3(0.0, 0.24, 0.0), sideways) * ADVANCE;
            self.impulse_ticks = 7;
            self.dodge_wait = (36 + rng.int(64)) as u16 * MANEUVER_INTERVAL_MULTIPLIER;
        }
        if self.impulse_ticks > 0 {
            mob.velocity = self.impulse;
            self.impulse = self.impulse * 0.91;
            self.impulse_ticks -= 1;
            return;
        }

        let offset = from - center;
        let distance = offset.x.hypot(offset.z);
        let height = 1.6 + f64::from(mob.id % 3) * 0.55;
        let desired_y = ((center.y + height - from.y) * 0.16).clamp(-0.2, 0.24);
        let radial = ((6.0 - distance) * 0.15).clamp(-0.95, 0.82);
        let advance = away * radial;
        let sideways = if visible {
            tangent() * if distance > 9.0 { 0.5 } else { 0.75 }
        } else {
            tangent() * 1.15
        };
        let mut direction = advance + sideways + v3(0.0, desired_y / ADVANCE, 0.0);
        if self.reposition == 0 && (!visible || distance < 3.0) {
            // Commit to a side for several ticks, switching only if the path is blocked.
            let step = flight::safe_velocity(host, level, mob.entity, mob.position, direction * ADVANCE);
            if step.length() < 0.1 || crate::dot(step, direction) < 0.07 {
                self.heading = -self.heading;
                direction = advance + v3(-sideways.x, desired_y / ADVANCE + 0.32, -sideways.z);
            }
            self.reposition = 14;
        }
        mob.velocity = direction * ADVANCE;
    }

    fn step_volley(
        &mut self,
        host: &mut dyn ServerHost,
        level: LevelRef,
        mob: &MobFrame,
        from: V3,
        aim: V3,
        away: V3,
        clear: bool,
        rng: &mut Rng,
    ) {
        self.cooldown = self.cooldown.saturating_sub(1);
        if !clear {
            if self.burst.take().is_some() {
                self.cooldown = 12;
            }
            return;
        }
        if self.burst.is_none() && self.cooldown == 0 {
            let (kind, remaining) = match rng.int(5) {
                0 | 1 => (Volley::Focus, 4),
                2 | 3 => (Volley::Fan, 2),
                _ => (Volley::Recoil, 5),
            };
            self.burst = Some(Burst { kind, remaining, wait: 0 });
            crate::voices::phantom_attack(host, level, mob.position.array());
            if matches!(kind, Volley::Recoil)
                && rng.int(u32::from(MANEUVER_INTERVAL_MULTIPLIER)) == 0
            {
                self.impulse = (away * 0.64 + v3(0.0, 0.13, 0.0)).normalize() * ADVANCE;
                self.impulse_ticks = 12;
                self.dodge_wait = self.dodge_wait.max(16);
            }
        }
        let Some(burst) = &mut self.burst else { return };
        if burst.wait > 0 {
            burst.wait -= 1;
            return;
        }
        let (offsets, form, interval): (&[f32], u8, u8) = match burst.kind {
            Volley::Focus => (&[0.0], form::PEARL, 3),
            Volley::Fan => (&[-7.0, 0.0, 7.0], form::SMALL, 7),
            Volley::Recoil => (&[0.0], form::LIGHT, 2),
        };
        let color = (mob.id % 8) as u8;
        if let Ok(mut fired) = FIRED.lock() {
            for (index, &spread) in offsets.iter().enumerate() {
                let direction = if spread == 0.0 { aim } else {
                    crate::vec::rotate(v3(0.0, 1.0, 0.0), aim, spread)
                };
                let data = shot::shot_full(form, color, shot::SIZE[form as usize], 2.4, 0, 22, 0);
                let bullet = Shot::new(from, direction, 0.0, v3(0.0, 1.0, 0.0),
                    0.0, 0, SHOT_SPEED, SHOT_SPEED, 0.0, V3::ZERO, data);
                fired.push((mob.id, bullet, index == 0));
            }
        }
        burst.remaining -= 1;
        burst.wait = interval - 1;
        if burst.remaining == 0 {
            self.burst = None;
            self.cooldown = (26 + rng.int(22)) as u8;
        }
    }
}

fn unit(v: V3, fallback: V3) -> V3 {
    if v.length() > 1e-6 { v.normalize() } else { fallback }
}

fn aim_direction(from: V3, to: V3, motion: V3) -> V3 {
    let offset = to - from;
    let horizontal = v3(motion.x, 0.0, motion.z);
    let motion = horizontal * (0.42 / horizontal.length().max(0.42))
        + v3(0.0, motion.y.clamp(-0.16, 0.16), 0.0);
    // Phantoms already receive the species speed multiplier when the shot enters the world.
    let speed = SHOT_SPEED * shot::FAST_SPECIES_SPEED * shot::DANMAKU_SPEED;
    let mut travel = offset.length() / speed;
    for _ in 0..3 {
        travel = (offset + motion * travel.min(10.0)).length() / speed;
    }
    unit(offset + motion * travel.min(10.0), v3(0.0, 0.0, 1.0))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn moving_target_intercepts_the_same_shot_path_players_see() {
        let target = v3(0.0, 1.0, 8.0);
        let motion = v3(0.24, 0.0, 0.0);
        let aim = aim_direction(V3::ZERO, target, motion);
        let speed = SHOT_SPEED * shot::FAST_SPECIES_SPEED * shot::DANMAKU_SPEED;
        let t = target.z / (aim.z * speed);
        assert!((aim * (t * speed) - (target + motion * t)).length() < 0.05);
        assert_eq!(aim_direction(V3::ZERO, target, V3::ZERO), target.normalize());
    }
}
