//! Danmaku parried by Youmu (Touhou Items' spell): while a player has [`PARRYING`] on her, a shot
//! that reaches her goes back to who fired it as hers, and [`PARRIED`] tells Touhou Items whose it was.

use mod_api::ServerHost;

use crate::shot::Shot;
use crate::vec::{V3, v3};

const PARRYING: &str = "thkaguyamod.parrying";
const PARRIED: &str = "thkaguyamod.parried.";
/// How far outside her body a parry reaches, as in Touhou Items.
const REACH: f64 = 1.0;
const BACK_SPEED: f64 = 1.4;
const BACK_TICKS: i32 = 80;

pub struct Parrier {
    id: u32,
    body: [[f64; 3]; 2],
}

/// The players of `ids` who parry now.
pub fn parriers(host: &dyn ServerHost, ids: impl Iterator<Item = u32>) -> Vec<Parrier> {
    ids.filter_map(|id| {
        let e = host.entity(id)?;
        if !e.tags(host)?.iter().any(|t| t == PARRYING) {
            return None;
        }
        Some(Parrier { id, body: crate::bounds(host, e)? })
    })
    .collect()
}

/// Who parries a shot of `owner` that goes from `prev` to `pos`, `half` wide.
pub fn by(all: &[Parrier], owner: u32, prev: V3, pos: V3, half: f64) -> Option<u32> {
    let way = pos - prev;
    let long = way.length();
    let dir = if long > 1e-9 { way * (1.0 / long) } else { v3(0.0, 1.0, 0.0) };
    all.iter()
        .find(|p| p.id != owner && crate::ray_box(prev, dir, long.max(1e-6), crate::grow(p.body, REACH + half)).is_some())
        .map(|p| p.id)
}

/// Sends `s` to `to`: the same shot, flying straight.
pub fn turn_back(s: &mut Shot, to: V3) {
    let way = to - s.pos;
    let way = if way.length() > 1e-6 { way.normalize() } else { -s.angle };
    let speed = s.speed().max(BACK_SPEED);
    s.prev = s.pos;
    s.angle = way;
    s.motion = way * speed;
    (s.limit, s.accel, s.gravity) = (speed, 0.0, V3::ZERO);
    (s.rot_speed, s.special) = (0.0, 0);
    s.end = s.ticks + BACK_TICKS;
}

pub fn tell(host: &mut dyn ServerHost, by: u32, owner: u32) {
    if let Some(e) = host.entity(by) {
        let _ = e.add_tag(host, &format!("{PARRIED}{owner}"));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_parry_reaches_a_block_round_her_and_not_her_own() {
        let all = [Parrier { id: 3, body: [[-0.3, 0.0, -0.3], [0.3, 1.8, 0.3]] }];
        let (far, near) = (v3(5.0, 1.0, 0.0), v3(1.2, 1.0, 0.0));
        assert_eq!(by(&all, 9, far, near, 0.0), Some(3));
        assert_eq!(by(&all, 3, far, near, 0.0), None);
        assert_eq!(by(&all, 9, far, v3(1.6, 1.0, 0.0), 0.0), None);
    }
}
