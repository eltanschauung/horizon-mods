//! Yukari's Gap Pearl. Only Yukari (Lunatic tags her `gensokyo_flight.perk.yukari`) can throw
//! it, or anyone in creative. A gap flies straight where she looks, far: a mob in the way swaps
//! places with her, otherwise she lands where it hits. Free, on a recharge that shows on the item; an awake heart
//! reaches further and recharges sooner. She starts with it, soulbound (Lunatic).

use std::collections::HashMap;
use std::sync::{LazyLock, Mutex};

use mod_api::{BlockFace, ClipBlock, ClipFluid, ServerHost, SoundSource, Text};

use crate::sdk::{Caster, SpellHost};

const YUKARI_TAG: &str = "gensokyo_flight.perk.yukari";
const AWAKE_TAG: &str = "gensokyo_flight.heart_awake";
pub const RANGE: f64 = 96.0;
pub const AWAKE_RANGE: f64 = 128.0;
/// The recharge, in milliseconds.
pub const RECHARGE: u64 = 10_000;
pub const AWAKE_RECHARGE: u64 = 8000;
/// What the pearl never swaps with.
const NO_SWAP: [&str; 3] = ["minecraft:ender_dragon", "minecraft:armor_stand", "minecraft:player"];

static READY: LazyLock<Mutex<HashMap<u128, std::time::Instant>>> = LazyLock::new(Default::default);

pub fn look(yaw: f32, pitch: f32) -> [f64; 3] {
    let (yaw, pitch) = (f64::from(yaw).to_radians(), f64::from(pitch).to_radians());
    [-yaw.sin() * pitch.cos(), -pitch.sin(), yaw.cos() * pitch.cos()]
}

fn along(from: [f64; 3], d: [f64; 3], t: f64) -> [f64; 3] {
    [from[0] + d[0] * t, from[1] + d[1] * t, from[2] + d[2] * t]
}

fn distance(a: [f64; 3], b: [f64; 3]) -> f64 {
    ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt()
}

/// Whether `at` is in `b` grown by `grow` on every side.
pub fn in_box(b: [[f64; 3]; 2], at: [f64; 3], grow: f64) -> bool {
    (0..3).all(|i| at[i] >= b[0][i] - grow && at[i] <= b[1][i] + grow)
}

fn tell(host: &mut dyn ServerHost, p: &Caster, text: &str) {
    host.action_bar(p.uuid, Text::literal(text));
}

pub fn throw(host: &mut dyn ServerHost, p: &Caster, me: u32) {
    let Some(e) = host.entity(me) else { return };
    let tags = e.tags(host).unwrap_or_default();
    if p.game_mode != 1 && !tags.iter().any(|t| t == YUKARI_TAG) {
        if crate::items::cooled(p.uuid, "gap_pearl_who", std::time::Duration::from_secs(2)) {
            tell(host, p, "Only Yukari can open a gap with this");
        }
        return;
    }
    let awake = tags.iter().any(|t| t == AWAKE_TAG);
    let now = std::time::Instant::now();
    if let Some(left) = READY.lock().ok().and_then(|r| r.get(&p.uuid).copied()).filter(|t| !p.rested && *t > now) {
        if crate::items::cooled(p.uuid, "gap_pearl_wait", std::time::Duration::from_millis(500)) {
            tell(host, p, &format!("Gap Pearl recharging: {}s", (left - now).as_secs() + 1));
        }
        return;
    }
    let text = gap(host, me, if awake { AWAKE_RANGE } else { RANGE });
    // In creative too; only `/lunatic recharge off` spares it.
    if text.is_some() && !p.rested {
        let ms = if awake { AWAKE_RECHARGE } else { RECHARGE };
        let wait = std::time::Duration::from_millis(ms);
        // Lunatic shows it on the item.
        if let Some(e) = host.entity(me) {
            let _ = e.add_tag(host, &format!("lunatic.pearl_thrown.{}", ms / 50));
        }
        READY.lock().ok().map(|mut r| r.insert(p.uuid, now + wait));
    }
    tell(host, p, &text.unwrap_or_else(|| "Nothing in reach".into()));
}

/// A swap with the first mob on the line, or a landing where it hits. `None` when it hits nothing
/// in reach.
fn gap(host: &mut dyn ServerHost, me: u32, range: f64) -> Option<String> {
    let e = host.entity(me)?;
    let level = e.level(host)?;
    let eye = e.eye_position(host)?;
    let [yaw, pitch] = e.rotation(host)?;
    let d = look(yaw, pitch);
    let hit = level.clip(host, eye, along(eye, d, range), ClipBlock::Collider, ClipFluid::None).filter(|h| !h.miss && !h.world_border);
    let wall = hit.as_ref().map_or(range, |h| distance(eye, h.location));
    let mut t = 1.0;
    while t < wall {
        let at = along(eye, d, t);
        let near = level.entities_in(host, [at[0] - 2.0, at[1] - 2.0, at[2] - 2.0], [at[0] + 2.0, at[1] + 2.0, at[2] + 2.0]).unwrap_or_default();
        for o in near {
            if o.id() == e.id() || host.living(o).is_none() {
                continue;
            }
            let kind = o.kind(host).map(|k| k.id(host)).unwrap_or_default();
            if NO_SWAP.contains(&kind.as_str()) {
                continue;
            }
            let Some(b) = o.bounding_box(host) else { continue };
            if !in_box(b, at, 0.3) {
                continue;
            }
            let (Some(mine), Some(theirs)) = (e.position(host), o.position(host)) else { continue };
            let _ = o.teleport_to(host, mine, None);
            let _ = e.teleport_to(host, theirs, None);
            let _ = e.reset_fall_distance(host);
            level.play_sound(host, "minecraft:entity.enderman.teleport", mine, SoundSource::Players, 1.0, 1.2);
            level.play_sound(host, "minecraft:entity.enderman.teleport", theirs, SoundSource::Players, 1.0, 0.9);
            return Some("Swapped!".into());
        }
        t += 0.75;
    }
    let hit = hit?;
    let mut to = along(hit.location, d, -0.5);
    match hit.face {
        BlockFace::Up => to[1] = hit.location[1],
        BlockFace::Down => to[1] = hit.location[1] - 1.9,
        _ => {}
    }
    let from = e.position(host)?;
    let _ = e.teleport_to(host, to, None);
    let _ = e.reset_fall_distance(host);
    level.play_sound(host, "minecraft:entity.enderman.teleport", from, SoundSource::Players, 1.0, 1.0);
    level.play_sound(host, "minecraft:entity.enderman.teleport", to, SoundSource::Players, 1.0, 1.0);
    Some(format!("Gap! {:.0} blocks", distance(from, to)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_looks_where_she_faces() {
        let d = look(0.0, 0.0);
        assert!((d[2] - 1.0).abs() < 1.0e-9 && d[0].abs() < 1.0e-9);
        assert!(in_box([[0.0; 3], [1.0; 3]], [1.2, 0.5, 0.5], 0.3));
        assert!(!in_box([[0.0; 3], [1.0; 3]], [1.4, 0.5, 0.5], 0.3));
    }
}
