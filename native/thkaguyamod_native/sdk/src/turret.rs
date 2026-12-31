//! Nitori's laser turrets. The Upgraded Kappa Wrench's other fire throws a Kappa Alloy; where it
//! lands stands a turret on a Kappa Cell, which lasers enemies near it by itself for a while.
//! An alloy that hits a turret of hers makes it the next one up. Each step takes FE, from the
//! wrench or else from her heart, and PE. The models are Mekanism Turrets' in Kappa colours.
//!
//! What can be hurt of it is its body, an unseen mannequin in the same place: hostile mobs nearer
//! to it than to who they are after go for it, and what its laser hurts turns on it.

use std::collections::HashMap;
use std::sync::{LazyLock, Mutex};
use std::time::Duration;

use mod_api::{Compound, Host, ServerHost, Tag, Text};

use crate::items::{cooled, sound};
use crate::props::{Drawn, Thing, muzzle, puff};
use crate::sdk::{Caster, SpellHost};
use crate::suwako::{noise, stopped};
use crate::vec::{V3, angle, v3};
use crate::wrench;

const PE_COST_TAG: &str = "gensokyo_flight.pe_cost.";
const WAIT: Duration = Duration::from_millis(700);
const DAMAGE: f32 = 5.0;
const SPEED: f64 = 1.5;
const GRAVITY: f64 = 0.03;
/// Ticks an alloy flies at most, and how far down from where it struck there may be ground.
const FLIES: u32 = 60;
const DROP: f64 = 8.0;
/// How many stand at once for one player: another sends the oldest away.
const MOST: usize = 1;
/// Ticks one stands from when it was set or made better, and how far its maker may go from it.
const STANDS: u32 = 3 * 60 * 20;
const LEASH: f64 = 96.0;
/// An alloy that lands this near one is for that one.
const NEAR: f64 = 1.3;
/// Ticks between looks for an enemy, and that a beam shows.
const LOOK: u32 = 5;
/// On the body, and with its id on its maker: Touhou Mobs looks for both.
const BODY_TAG: &str = "thkaguyamod.turret";
const MAKER_TAG: &str = "thkaguyamod.turret_body.";
/// Ticks between calls to the hostile mobs about, and how far those are heard.
const CALL: u32 = 10;
const HEARD: f64 = 18.0;
const BEAM: u8 = 5;

/// What a turret of a level costs to set or to turn into, and what its laser does.
pub struct Level {
    pub fe: u32,
    pub pe: i32,
    pub damage: f32,
    pub reach: f64,
    pub every: u32,
    pub health: f32,
}

pub const LEVELS: [Level; 4] = [
    Level { fe: 50_000, pe: 2, damage: 5.0, reach: 14.0, every: 25, health: 60.0 },
    Level { fe: 100_000, pe: 3, damage: 7.0, reach: 18.0, every: 20, health: 90.0 },
    Level { fe: 200_000, pe: 4, damage: 9.0, reach: 22.0, every: 16, health: 130.0 },
    Level { fe: 400_000, pe: 6, damage: 12.0, reach: 26.0, every: 12, health: 180.0 },
];

struct Alloy {
    player: u128,
    entity: u32,
    id: u32,
    dimension: String,
    at: V3,
    motion: V3,
    age: u32,
}

struct Turret {
    player: u128,
    entity: u32,
    id: u32,
    dimension: String,
    /// The ground it stands on.
    at: V3,
    level: usize,
    left: u32,
    clock: u32,
    /// The clock its laser is ready again at.
    ready: u32,
    target: Option<u32>,
    aim: V3,
    beam: u8,
    body: u32,
}

#[derive(Default)]
struct State {
    next: u32,
    alloys: Vec<Alloy>,
    turrets: Vec<Turret>,
}

static STATE: LazyLock<Mutex<State>> = LazyLock::new(Default::default);
/// The bodies that stand, and whose.
static BODIES: LazyLock<Mutex<HashMap<u32, u32>>> = LazyLock::new(Default::default);

pub fn forget() {
    if let Ok(mut s) = STATE.lock() {
        *s = State::default();
    }
    if let Ok(mut b) = BODIES.lock() {
        b.clear();
    }
}

/// Whether `id` is a turret's body.
pub fn is_body(id: u32) -> bool {
    BODIES.lock().is_ok_and(|b| b.contains_key(&id))
}

/// Whether `causing` does the body `victim` no harm: its maker.
pub fn spared(victim: u32, causing: i32) -> bool {
    causing > 0 && BODIES.lock().is_ok_and(|b| b.get(&victim) == Some(&(causing as u32)))
}

/// Whether what is loaded is the body of a turret of before: those don't outlast the world's close.
pub fn left_over(host: &dyn Host, id: u32) -> bool {
    host.entity(id).and_then(|e| e.tags(host)).is_some_and(|t| t.iter().any(|t| t == BODY_TAG))
}

/// Gives a turret's body the health of its level, all of it.
fn whole(host: &mut dyn ServerHost, body: u32, level: usize) {
    if let Some(l) = host.entity(body).and_then(|e| host.living(e)) {
        let _ = l.set_attribute_base(host, "minecraft:max_health", f64::from(LEVELS[level].health));
        let _ = l.set_health(host, LEVELS[level].health);
    }
}

fn unmark(host: &mut dyn ServerHost, player: u128) {
    let Some(e) = host.player(player).map(|p| p.entity()) else { return };
    for tag in e.tags(host).unwrap_or_default() {
        if tag.starts_with(MAKER_TAG) {
            let _ = e.remove_tag(host, &tag);
        }
    }
}

fn stand(host: &mut dyn ServerHost, a: &Alloy, at: V3) -> Option<u32> {
    let nbt: Compound = [
        ("immovable".into(), Tag::Byte(1)),
        ("hide_description".into(), Tag::Byte(1)),
        ("Silent".into(), Tag::Byte(1)),
        ("Invisible".into(), Tag::Byte(1)),
        ("CustomName".into(), Tag::String("Kappa Turret".into())),
        ("Tags".into(), Tag::List(vec![Tag::String(BODY_TAG.into())])),
    ]
    .into();
    let body = host.summon(&a.dimension, "minecraft:mannequin", at.array(), nbt)?;
    if let Ok(mut b) = BODIES.lock() {
        b.insert(body, a.entity);
    }
    if let Some(e) = host.entity(body) {
        let _ = e.set_invisible(host, true);
        if let Some(l) = host.living(e) {
            let _ = l.set_attribute_base(host, "minecraft:scale", 0.8);
        }
    }
    whole(host, body, 0);
    unmark(host, a.player);
    if let Some(p) = host.player(a.player) {
        let _ = p.entity().add_tag(host, &format!("{MAKER_TAG}{body}"));
    }
    Some(body)
}

/// Takes a turret's body away.
fn fall(host: &mut dyn ServerHost, t: &Turret) {
    if let Some(e) = host.entity(t.body) {
        let _ = e.discard(host);
    }
    if let Ok(mut b) = BODIES.lock() {
        b.remove(&t.body);
    }
    unmark(host, t.player);
}

/// The hostile mobs that go for a turret unasked. Others do once they are after a player, or are hurt.
fn hostile(kind: &str) -> bool {
    kind.strip_prefix("minecraft:").is_some_and(|k| {
        matches!(
            k,
            "blaze" | "bogged" | "cave_spider" | "creeper" | "drowned" | "elder_guardian" | "endermite" | "evoker" | "ghast" | "giant"
                | "guardian" | "hoglin" | "husk" | "illusioner" | "magma_cube" | "parched" | "phantom" | "pillager" | "ravager" | "shulker"
                | "silverfish" | "skeleton" | "slime" | "spider" | "stray" | "vex" | "vindicator" | "witch" | "wither_skeleton" | "zoglin"
                | "zombie" | "zombie_villager" | "camel_husk"
        )
    })
}

/// Whether a mob `far` from a turret goes for it: with nobody else in mind if it is hostile, or
/// when the player it is after is farther off.
pub fn draws(hostile: bool, far: f64, player: Option<f64>) -> bool {
    far <= HEARD && player.map_or(hostile, |p| far < p)
}

/// Calls the mobs about to the turret. Touhou Mobs sees to its own.
fn call(host: &mut dyn ServerHost, t: &Turret, bodies: &[(u32, String, Box3)]) {
    let Some(me) = host.entity(t.body).and_then(|e| host.living(e)) else { return };
    let mid = t.at + v3(0.0, 0.8, 0.0);
    for (id, kind, b) in bodies {
        let at = crate::middle(*b);
        let far = (at - mid).length();
        if far > HEARD || kind.starts_with("thmobs:") || !crate::scan::enemy(kind) {
            continue;
        }
        let Some(mob) = host.entity(*id).and_then(|e| host.mob(e)) else { continue };
        let after = mob.target(host).map(|l| l.entity());
        let player = match after {
            Some(e) if e.kind(host).is_some_and(|k| k.id(host) == "minecraft:player") => {
                e.position(host).map(|p| (V3::from_array(p) - at).length())
            }
            // Someone else is fighting it.
            Some(_) => continue,
            None => None,
        };
        if draws(hostile(kind), far, player) && stopped(host, &t.dimension, at, mid).is_none() {
            let _ = mob.set_target(host, Some(me));
        }
    }
}

fn say(host: &mut dyn ServerHost, player: u128, text: String) {
    host.action_bar(player, Text::literal(text));
}

/// The other fire: an alloy, for what a shot costs.
pub fn throw(host: &mut dyn ServerHost, p: &Caster) {
    if !cooled(p.uuid, "wrench_alloy", WAIT) || !wrench::pay_shot(host, p) {
        return;
    }
    let way = angle(p.yaw, p.pitch);
    let at = V3::from_array(p.position) + v3(0.0, f64::from(p.eye_height) - 0.1, 0.0) + way * 0.5;
    if let Ok(mut s) = STATE.lock() {
        s.next = s.next.wrapping_add(1);
        let id = s.next;
        s.alloys.push(Alloy { player: p.uuid, entity: p.entity_id as u32, id, dimension: p.dimension.clone(), at, motion: way * SPEED, age: 0 });
    }
    sound(host, p, "minecraft:entity.snowball.throw", 0.8);
}

/// Takes what `level` costs her: all of it, or nothing and she is told what is missing.
fn pays(host: &mut dyn ServerHost, p: &Caster, level: &Level) -> bool {
    if p.game_mode == 1 || p.free {
        return true;
    }
    let me = p.entity_id as u32;
    if crate::tome::pe_now(host, me) < level.pe {
        say(host, p.uuid, format!("The turret needs {} PE in your heart", level.pe));
        return false;
    }
    let cost = wrench::cost_of(host, p, level.fe);
    if !wrench::pay_wrench_or_heart(host, p, cost) {
        say(host, p.uuid, format!("The turret needs {cost} FE in the wrench or in your heart"));
        return false;
    }
    if let Some(e) = host.entity(me) {
        let _ = e.add_tag(host, &format!("{PE_COST_TAG}{}", level.pe * 10));
    }
    true
}

type Box3 = [[f64; 3]; 2];

fn box_of(at: V3) -> Box3 {
    [[at.x - 0.6, at.y, at.z - 0.6], [at.x + 0.6, at.y + 1.5, at.z + 0.6]]
}

/// What a turret an alloy has reached becomes: the next one up, or none is.
pub fn next_level(level: usize) -> Option<usize> {
    (level + 1 < LEVELS.len()).then_some(level + 1)
}

fn better(host: &mut dyn ServerHost, p: &Caster, t: &mut Turret) {
    let Some(next) = next_level(t.level) else {
        say(host, p.uuid, "This turret is as good as they get".to_owned());
        return;
    };
    if !pays(host, p, &LEVELS[next]) {
        return;
    }
    (t.level, t.left) = (next, STANDS);
    whole(host, t.body, next);
    say(host, p.uuid, format!("Turret level {}", next + 1));
    noise(host, &t.dimension, t.at, "minecraft:block.smithing_table.use", 1.0, 1.0 + next as f32 * 0.15);
    puff(host, &t.dimension, "minecraft:electric_spark", t.at + v3(0.0, 0.8, 0.0), 0.4, 0.1, 12);
}

/// Sets one where an alloy came down, if there is ground and room.
fn set(host: &mut dyn ServerHost, p: &Caster, a: &Alloy, spot: V3, turrets: &mut Vec<Turret>) {
    let Some(ground) = stopped(host, &a.dimension, spot + v3(0.0, 0.1, 0.0), spot - v3(0.0, DROP, 0.0)) else { return };
    if let Some(t) = turrets.iter_mut().find(|t| t.player == a.player && t.dimension == a.dimension && (t.at - ground).length() < NEAR) {
        better(host, p, t);
        return;
    }
    if stopped(host, &a.dimension, ground + v3(0.0, 0.05, 0.0), ground + v3(0.0, 1.2, 0.0)).is_some() {
        say(host, p.uuid, "No room for a turret there".to_owned());
        return;
    }
    if !pays(host, p, &LEVELS[0]) {
        return;
    }
    if turrets.iter().filter(|t| t.player == a.player).count() >= MOST
        && let Some(oldest) = turrets.iter().position(|t| t.player == a.player)
    {
        let old = turrets.remove(oldest);
        fall(host, &old);
        puff(host, &old.dimension, "minecraft:poof", old.at + v3(0.0, 0.6, 0.0), 0.3, 0.02, 10);
    }
    let Some(body) = stand(host, a, ground) else { return };
    let aim = v3(a.motion.x, 0.0, a.motion.z);
    turrets.push(Turret {
        player: a.player,
        entity: a.entity,
        id: a.id,
        dimension: a.dimension.clone(),
        at: ground,
        level: 0,
        left: STANDS,
        clock: 0,
        ready: 10,
        target: None,
        aim: if aim.length() > 1e-6 { aim.normalize() } else { v3(0.0, 0.0, 1.0) },
        beam: 0,
        body,
    });
    noise(host, &a.dimension, ground, "minecraft:block.netherite_block.place", 1.0, 1.2);
    puff(host, &a.dimension, "minecraft:electric_spark", ground + v3(0.0, 0.6, 0.0), 0.4, 0.1, 10);
}

/// One tick of an alloy's flight: true once it is down or gone.
fn fly(host: &mut dyn ServerHost, p: &Caster, a: &mut Alloy, turrets: &mut Vec<Turret>) -> bool {
    a.age += 1;
    if a.age > FLIES {
        return true;
    }
    let far = a.motion.length().max(1e-6);
    let way = a.motion * (1.0 / far);
    let wall = stopped(host, &a.dimension, a.at, a.at + a.motion);
    let reach = wall.map_or(far, |w| (w - a.at).length());
    let turret = turrets
        .iter()
        .enumerate()
        .filter(|(_, t)| t.player == a.player && t.dimension == a.dimension)
        .filter_map(|(i, t)| Some((i, crate::ray_box(a.at, way, reach.max(1e-6), box_of(t.at))?)))
        .min_by(|a, b| a.1.total_cmp(&b.1));
    let struck = crate::bodies(host, &a.dimension)
        .into_iter()
        .filter(|(id, kind, _)| *id != a.entity && !kind.starts_with("alice_dolls:"))
        .filter_map(|(id, kind, b)| Some((id, kind, b, crate::ray_box(a.at, way, reach.max(1e-6), crate::grow(b, 0.25))?)))
        .min_by(|a, b| a.3.total_cmp(&b.3));
    if let Some((i, d)) = turret
        && struck.as_ref().is_none_or(|s| d <= s.3)
    {
        better(host, p, &mut turrets[i]);
        return true;
    }
    if let Some((id, kind, b, _)) = struck {
        if !crate::own_pet(host, id, &kind, a.entity) {
            let _ = host.hurt_in(&a.dimension, id, DAMAGE, "minecraft:thrown", Some(a.entity));
        }
        let mid = crate::middle(b);
        // Beside it, on the side it came from.
        let wide = (b[1][0] - b[0][0]).max(b[1][2] - b[0][2]) * 0.5 + 0.7;
        let back = v3(-way.x, 0.0, -way.z);
        let back = if back.length() > 1e-6 { back.normalize() * wide } else { V3::ZERO };
        set(host, p, a, v3(mid.x, b[0][1] + 0.4, mid.z) + back, turrets);
        return true;
    }
    if let Some(wall) = wall {
        noise(host, &a.dimension, wall, "minecraft:block.metal.hit", 0.8, 1.2);
        // Off the wall by half a turret; on the ground, where it struck.
        set(host, p, a, wall - way * 0.35 + v3(0.0, 0.05, 0.0), turrets);
        return true;
    }
    a.at = a.at + a.motion;
    a.motion = a.motion - v3(0.0, GRAVITY, 0.0);
    false
}

/// One tick of a turret's: it turns to what it shoots, and shoots.
fn work(host: &mut dyn ServerHost, t: &mut Turret, bodies: &[(u32, String, Box3)]) {
    let level = &LEVELS[t.level];
    let eye = t.at + v3(0.0, muzzle(t.level), 0.0);
    t.clock += 1;
    t.beam = t.beam.saturating_sub(1);
    let looks = (t.clock + t.id) % LOOK == 0;
    let mut foe = t.target.and_then(|id| bodies.iter().find(|b| b.0 == id)).map(|b| (b.0, crate::middle(b.2)));
    if let Some((id, mid)) = foe
        && ((mid - eye).length() > level.reach
            || !host.entity(id).and_then(|e| host.living(e)).and_then(|l| l.health(host)).is_some_and(|h| h > 0.0)
            || looks && stopped(host, &t.dimension, eye, mid).is_some())
    {
        foe = None;
    }
    if foe.is_none() && looks {
        let mut near: Vec<(f64, u32, V3)> = bodies
            .iter()
            .filter(|(id, kind, _)| *id != t.entity && crate::scan::enemy(kind))
            .map(|(id, _, b)| ((crate::middle(*b) - eye).length(), *id, crate::middle(*b)))
            .filter(|n| n.0 <= level.reach)
            .collect();
        near.sort_by(|a, b| a.0.total_cmp(&b.0));
        // The nearest it can see: it tries a few and no more.
        foe = near.into_iter().take(6).find_map(|(_, id, mid)| {
            let kind = &bodies.iter().find(|b| b.0 == id)?.1;
            let alive = host.entity(id).and_then(|e| host.living(e)).and_then(|l| l.health(host)).is_some_and(|h| h > 0.0);
            (alive && !crate::own_pet(host, id, kind, t.entity) && stopped(host, &t.dimension, eye, mid).is_none()).then_some((id, mid))
        });
    }
    t.target = foe.map(|f| f.0);
    let Some((id, mid)) = foe else {
        t.beam = 0;
        return;
    };
    t.aim = mid - eye;
    if t.clock >= t.ready {
        t.ready = t.clock + level.every;
        t.beam = BEAM;
        // It is the turret they turn on, but its maker's kill.
        let left = host.entity(id).and_then(|e| host.living(e)).and_then(|l| l.health(host)).unwrap_or(0.0);
        let by = if last_blow(left, level.damage) { t.entity } else { t.body };
        crate::beam_hurt(host, &t.dimension, id, level.damage, by);
        noise(host, &t.dimension, eye, "minecraft:entity.guardian.attack", 0.4, 1.6);
    }
}

/// Whether a hit of `damage` may be what fells one with `left` health.
pub fn last_blow(left: f32, damage: f32) -> bool {
    left <= damage * 1.5
}

/// How it is drawn: longer than a block, the way is a beam as well.
fn shown(t: &Turret) -> V3 {
    let far = t.aim.length().max(1e-6);
    let way = t.aim * (1.0 / far);
    if t.beam > 0 { way * far.max(1.2) } else { way * 0.5 }
}

/// Each server tick.
pub fn tick(host: &mut dyn ServerHost, drawn: &mut Vec<(String, Drawn)>) {
    let (alloys, mut turrets) = {
        let Ok(mut s) = STATE.lock() else { return };
        if s.alloys.is_empty() && s.turrets.is_empty() {
            return;
        }
        (std::mem::take(&mut s.alloys), std::mem::take(&mut s.turrets))
    };
    let casters = host.casters();
    let mut flying = Vec::new();
    for mut a in alloys {
        let Some(p) = casters.iter().find(|p| p.uuid == a.player && p.dimension == a.dimension && p.health > 0.0) else { continue };
        if !fly(host, p, &mut a, &mut turrets) {
            drawn.push((a.dimension.clone(), Drawn::Thing { what: Thing::Alloy, owner: a.id, at: a.at, way: a.motion }));
            flying.push(a);
        }
    }
    let mut seen: Vec<(String, Vec<(u32, String, Box3)>)> = Vec::new();
    turrets.retain_mut(|t| {
        t.left = t.left.saturating_sub(1);
        let hers = casters.iter().any(|p| {
            p.uuid == t.player && p.entity_id as u32 == t.entity && p.dimension == t.dimension && p.health > 0.0 && (V3::from_array(p.position) - t.at).length() <= LEASH
        });
        let stands = host.entity(t.body).and_then(|e| host.living(e)).and_then(|l| l.health(host)).is_some_and(|h| h > 0.0);
        if !stands && hers {
            fall(host, t);
            puff(host, &t.dimension, "minecraft:large_smoke", t.at + v3(0.0, 0.6, 0.0), 0.4, 0.04, 16);
            noise(host, &t.dimension, t.at, "minecraft:entity.iron_golem.death", 0.7, 1.4);
            if let Some(p) = casters.iter().find(|p| p.uuid == t.player) {
                say(host, p.uuid, "Your turret was destroyed".to_owned());
            }
            return false;
        }
        if t.left == 0 || !hers {
            fall(host, t);
            puff(host, &t.dimension, "minecraft:poof", t.at + v3(0.0, 0.6, 0.0), 0.3, 0.02, 10);
            noise(host, &t.dimension, t.at, "minecraft:block.beacon.deactivate", 0.6, 1.6);
            return false;
        }
        // Everything about is asked for once a level, and only when some turret needs it.
        let known = match seen.iter().position(|s| s.0 == t.dimension) {
            Some(i) => i,
            None if t.target.is_none() && (t.clock + 1 + t.id) % LOOK != 0 && (t.clock + t.id) % CALL != 0 => usize::MAX,
            None => {
                let all = crate::bodies(host, &t.dimension);
                seen.push((t.dimension.clone(), all));
                seen.len() - 1
            }
        };
        if (t.clock + t.id) % CALL == 0 && let Some(s) = seen.get(known) {
            call(host, t, &s.1);
        }
        work(host, t, seen.get(known).map_or(&[], |s| &s.1));
        drawn.push((t.dimension.clone(), Drawn::Thing { what: Thing::turret(t.level), owner: t.id, at: t.at, way: shown(t) }));
        true
    });
    if let Ok(mut s) = STATE.lock() {
        s.alloys.extend(flying);
        s.turrets.extend(turrets);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_level_costs_and_does_more() {
        for w in LEVELS.windows(2) {
            assert!(w[0].fe < w[1].fe && w[0].pe < w[1].pe);
            assert!(w[0].health < w[1].health);
            assert!(w[0].damage < w[1].damage && w[0].reach < w[1].reach && w[0].every > w[1].every);
        }
        // Not under the invulnerability a hit gives, or lasers would be lost.
        assert!(LEVELS[3].every > 10);
        // A full wrench pays for one from nothing to the best.
        assert!(LEVELS.iter().map(|l| l.fe).sum::<u32>() <= 1_000_000);
    }

    #[test]
    fn mobs_go_for_the_nearer() {
        assert!(draws(true, 10.0, None) && !draws(false, 10.0, None) && !draws(true, 30.0, None));
        assert!(draws(false, 6.0, Some(9.0)) && !draws(true, 9.0, Some(6.0)));
        assert!(hostile("minecraft:zombie") && !hostile("minecraft:iron_golem") && !hostile("minecraft:enderman"));
    }

    #[test]
    fn the_kill_is_its_makers() {
        assert!(last_blow(5.0, 5.0) && !last_blow(20.0, 5.0));
    }

    #[test]
    fn it_goes_up_to_the_last() {
        assert_eq!((next_level(0), next_level(2), next_level(3)), (Some(1), Some(3), None));
    }
}
