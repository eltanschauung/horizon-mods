//! Danmaku of other mods that is an entity of its own (Arcadian Dream's bullets, Lunatic's shots):
//! Junko steals it and Youmu parries it as they do ours. Any projectile a mod adds counts.

use mod_api::{EntityRef, ServerHost};

use crate::vec::V3;

pub struct Bullet {
    pub entity: EntityRef,
    pub owner: Option<u32>,
    /// One of Arcadian Dream's.
    pub arcadian: bool,
    pub pos: V3,
    /// Where it goes in a tick.
    pub motion: V3,
}

/// On a chain to who threw it.
const TETHERED: [&str; 1] = ["lunatic:gourd_flail"];

/// Whether a projectile of this kind is a mod's danmaku.
pub fn is(kind: &str) -> bool {
    !kind.starts_with("minecraft:") && !TETHERED.contains(&kind)
}

/// Those within `reach` of `at` that aren't `me`'s.
pub fn near(host: &dyn ServerHost, dimension: &str, at: V3, reach: f64, me: u32) -> Vec<Bullet> {
    let Some(level) = host.level(dimension) else { return Vec::new() };
    let found = level.entities_in(host, [at.x - reach, at.y - reach, at.z - reach], [at.x + reach, at.y + reach, at.z + reach]);
    found
        .unwrap_or_default()
        .into_iter()
        .filter_map(|entity| {
            let kind = entity.kind(host)?.id(host);
            if !is(&kind) {
                return None;
            }
            let owner = host.projectile(entity)?.owner(host).map(|o| o.id());
            let pos = V3::from_array(entity.position(host)?);
            let motion = entity.velocity(host).map_or(V3::ZERO, V3::from_array);
            (owner != Some(me)).then(|| Bullet { entity, owner, arcadian: kind.starts_with("arcadiandream:"), pos, motion })
        })
        .collect()
}

/// Sends it to `to` at `speed`, `me`'s now: whether it went.
pub fn send(host: &mut dyn ServerHost, b: &Bullet, me: EntityRef, to: V3, speed: f64) -> bool {
    let way = to - b.pos;
    let way = if way.length() > 1e-6 { way.normalize() } else { -b.motion };
    let Some(shot) = host.projectile(b.entity) else { return false };
    shot.set_owner(host, Some(me)) && b.entity.set_velocity(host, (way * b.motion.length().max(speed)).array())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn other_mods_danmaku_is_told_from_the_rest() {
        assert!(is("arcadiandream:circle_bullet") && is("lunatic:lampad_star_left_blue"));
        assert!(!is("lunatic:gourd_flail") && !is("minecraft:arrow"));
    }
}
