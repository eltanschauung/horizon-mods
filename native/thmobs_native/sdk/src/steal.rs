//! Danmaku stolen by Junko (Touhou Items' spell): while a player has [`STEALING`] on her, with her
//! reach in tenths of a block, shots that go past her without hitting her are taken, and
//! [`STOLEN`] tells Touhou Items how many.

use std::collections::HashMap;
use std::sync::{LazyLock, Mutex};
use std::time::{Duration, Instant};

use mod_api::ServerHost;

use crate::vec::V3;

const STEALING: &str = "thkaguyamod.stealing.";
const STOLEN: &str = "thkaguyamod.stolen.";
const MOST: u32 = 60;

/// Where each thief's middle was a tick ago.
static LAST: LazyLock<Mutex<HashMap<u32, (V3, Instant)>>> = LazyLock::new(Default::default);

pub struct Thief {
    id: u32,
    reach: f64,
    was: V3,
    now: V3,
    took: u32,
}

/// The players of `ids` who steal now.
pub fn thieves(host: &dyn ServerHost, ids: impl Iterator<Item = u32>) -> Vec<Thief> {
    let mut out = Vec::new();
    for id in ids {
        let Some(e) = host.entity(id) else { continue };
        let reach = e.tags(host).and_then(|t| t.iter().find_map(|t| t.strip_prefix(STEALING)?.parse::<u32>().ok()));
        let (Some(reach), Some(b)) = (reach, crate::bounds(host, e)) else { continue };
        let now = crate::middle(b);
        let last = LAST.lock().ok().and_then(|mut l| {
            l.retain(|_, (_, t)| t.elapsed() < Duration::from_millis(250));
            l.insert(id, (now, Instant::now()))
        });
        let was = last.map(|(at, _)| at).filter(|at| (*at - now).length() < 4.0).unwrap_or(now);
        out.push(Thief { id, reach: f64::from(reach) / 10.0, was, now, took: 0 });
    }
    out
}

fn dot(a: V3, b: V3) -> f64 {
    a.x * b.x + a.y * b.y + a.z * b.z
}

/// Whether what went from `prev` to `pos` came nearest a body that went from `was` to `now` in this
/// very move, and within `reach` of it.
fn passes(was: V3, now: V3, prev: V3, pos: V3, reach: f64) -> bool {
    let (a, b) = (prev - was, pos - now);
    let d = b - a;
    let long = dot(d, d);
    if long < 1e-9 || dot(a, d) >= 0.0 || dot(b, d) < 0.0 {
        return false;
    }
    (a + d * (-dot(a, d) / long)).length() <= reach
}

/// Touhou Items' Marisa used a bomb: shots but hers within this are gone.
const BOMBED: &str = "thkaguyamod.bombed";
pub const WIPES: f64 = 16.0;

/// The players who have, and where.
pub fn bombed(host: &dyn ServerHost, ids: impl Iterator<Item = u32>) -> Vec<(u32, V3)> {
    ids.filter_map(|id| {
        let e = host.entity(id)?;
        e.tags(host)?.iter().any(|t| t == BOMBED).then_some(())?;
        Some((id, crate::middle(crate::bounds(host, e)?)))
    })
    .collect()
}

/// Whether a shot that went from `prev` to `pos` this tick is stolen.
pub fn takes(thieves: &mut [Thief], prev: V3, pos: V3) -> bool {
    for t in thieves.iter_mut().filter(|t| t.took < MOST) {
        if passes(t.was, t.now, prev, pos, t.reach) {
            t.took += 1;
            return true;
        }
    }
    false
}

/// Says what each took.
pub fn tell(host: &mut dyn ServerHost, thieves: &[Thief]) {
    for t in thieves.iter().filter(|t| t.took > 0) {
        let Some(e) = host.entity(t.id) else { continue };
        let tags = e.tags(host).unwrap_or_default();
        let mut sum = t.took;
        for old in tags.iter() {
            if let Some(n) = old.strip_prefix(STOLEN) {
                sum += n.parse::<u32>().unwrap_or(0);
                let _ = e.remove_tag(host, old);
            }
        }
        let _ = e.add_tag(host, &format!("{STOLEN}{sum}"));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::vec::v3;

    #[test]
    fn a_shot_past_her_is_taken_and_one_far_off_is_not() {
        let her = V3::ZERO;
        let mut t = [Thief { id: 1, reach: 3.0, was: her, now: her, took: 0 }];
        assert!(!takes(&mut t, v3(2.0, 0.0, -3.0), v3(2.0, 0.0, -1.0)));
        assert!(takes(&mut t, v3(2.0, 0.0, -1.0), v3(2.0, 0.0, 1.0)));
        assert!(!takes(&mut t, v3(2.0, 0.0, 1.0), v3(2.0, 0.0, 3.0)));
        assert!(!takes(&mut t, v3(9.0, 0.0, -1.0), v3(9.0, 0.0, 1.0)));
        assert_eq!(t[0].took, 1);
    }
}
