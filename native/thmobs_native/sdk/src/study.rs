//! What a mob does, told to a player who studies it (Touhou Items' spell card copying): while a
//! player has [`STUDYING`] and the mob's entity id on them, the card it declares ([`CARD`] and its
//! number, `c` after it from a classic boss) and the plain danmaku it fires ([`SHOT`]) are put on
//! them as tags, which Touhou Items takes off.

use std::collections::HashMap;

use mod_api::ServerHost;

use crate::shot::{Shot, form};

const STUDYING: &str = "thkaguyamod.studying.";
const CARD: &str = "thkaguyamod.studied_card.";
const SHOT: &str = "thkaguyamod.studied_shot.";
/// Told in a tick at most, to each.
const MOST: usize = 48;

/// Who of `ids` studies which mob: players by mob.
pub fn students(host: &dyn ServerHost, ids: impl Iterator<Item = i32>) -> HashMap<u32, Vec<u32>> {
    let mut out: HashMap<u32, Vec<u32>> = HashMap::new();
    for id in ids.filter_map(|id| u32::try_from(id).ok()) {
        let mob = host.entity(id).and_then(|e| e.tags(host)).and_then(|t| t.iter().find_map(|t| t.strip_prefix(STUDYING)?.parse().ok()));
        if let Some(mob) = mob {
            out.entry(mob).or_default().push(id);
        }
    }
    out
}

/// Form, colour, size, damage, delay, end, where from, its way, first speed, limit and gain, its
/// pull, its axis, and its turn a tick until when. None for what is no plain shot.
pub fn words(s: &Shot) -> Option<String> {
    if s.is_laser() || matches!(s.form, form::HIDDEN | form::GAP) {
        return None;
    }
    let mut out = format!("{},{},{:.2},{:.2},{},{}", s.form, s.color, s.size, s.damage, s.delay, s.end);
    for v in [s.pos, s.angle] {
        out += &format!(",{:.3},{:.3},{:.3}", v.x, v.y, v.z);
    }
    out += &format!(",{:.3},{:.3},{:.3}", s.motion.length(), s.limit, s.accel);
    for v in [s.gravity, s.rotate] {
        out += &format!(",{:.3},{:.3},{:.3}", v.x, v.y, v.z);
    }
    Some(out + &format!(",{:.2},{}", s.rot_speed, s.rot_end))
}

pub fn shots(host: &mut dyn ServerHost, students: &[u32], fired: &[String]) {
    for e in students.iter().filter_map(|id| host.entity(*id)).collect::<Vec<_>>() {
        for s in fired.iter().take(MOST) {
            let _ = e.add_tag(host, &format!("{SHOT}{s}"));
        }
    }
}

pub fn card(host: &mut dyn ServerHost, students: &[u32], number: u32, classic: bool) {
    for e in students.iter().filter_map(|id| host.entity(*id)).collect::<Vec<_>>() {
        let _ = e.add_tag(host, &format!("{CARD}{number}{}", if classic { "c" } else { "" }));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::shot::shot;
    use crate::vec::{V3, v3};

    #[test]
    fn a_plain_shot_is_told_in_full_and_a_gap_not_at_all() {
        let of = |f| Shot::new(v3(1.0, 2.0, 3.0), v3(0.0, 0.0, 1.0), 0.0, v3(0.0, 1.0, 0.0), 0.0, 9999, 0.5, 0.8, 0.1, V3::ZERO, shot(f, 2, 0, 60, 0));
        let told = words(&of(form::KUNAI)).unwrap();
        assert_eq!(told.split(',').count(), 23);
        assert!(told.starts_with("13,2,") && told.contains(",0.500,0.800,0.100,"));
        assert!(told.split(',').all(|n| n.parse::<f64>().is_ok()));
        assert!(words(&of(form::GAP)).is_none());
    }
}
