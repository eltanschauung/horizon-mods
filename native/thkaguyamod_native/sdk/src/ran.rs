//! Ran's Shikigami Card. The attack key sends four shikigami out of it that fan out and then run
//! down whatever is before her, each its own if there are enough; the use key one great one, slow
//! to turn, that bursts into a ring where it strikes, or wherever it is when she uses the card again.
//! What she looks at with the card in her hand is remembered for a while, behind walls too, and
//! where a wall is in the way they look for a way round it ([`crate::way`]).

use std::collections::HashMap;
use std::sync::{LazyLock, Mutex};
use std::time::Duration;

use mod_api::{Hand, ItemPlace, ServerHost, Text};

use crate::items::{color, cooled, sound};
use crate::sdk::{Caster, SpellHost};
use crate::shot::{Shot, form, shot_full};
use crate::vec::{V3, angle, v3};

pub const CARD: &str = "lunatic:ran_shikigami_card";

const SEEKERS: usize = 4;
const SEEKER_DAMAGE: f32 = 4.0;
const SEEKER_LEVELS: f32 = 0.04;
const GREAT_DAMAGE: f32 = 9.0;
const GREAT_LEVELS: f32 = 0.08;
const BURST: usize = 12;
const BURST_DAMAGE: f32 = 3.0;
/// How near what it hunts the great one bursts, off its middle.
const NEAR: f64 = 1.8;
/// Ticks a seeker flies out before it turns.
const OUT: i32 = 4;
/// How far one looks for something else once what it hunted is gone, and how far off its way.
const SEES: f64 = 24.0;
const SEES_COS: f64 = 0.35;
/// How long she remembers what she looked at (ticks), and how far off it still is hers to hunt.
const REMEMBERS: u64 = 10 * 20;
const REMEMBERS_REACH: f64 = 64.0;
/// Round a wall: how fast one flies at most and how far it turns in a tick (degrees), after how many
/// ticks it looks for a new way, how many blocks it looks into, and how much longer it lives.
const ROUND_SPEED: f64 = 0.7;
const ROUND_TURN: f64 = 45.0;
const ROUND_AGAIN: u64 = 10;
const ROUND_BLOCKS: usize = 2500;
const ROUND_LIFE: i32 = 80;
/// Ways looked for in a tick, all of them together: one takes a while.
const ROUND_EACH_TICK: u32 = 2;

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Seeker,
    Great,
    /// A great one that goes straight on.
    Free,
}

impl Kind {
    /// Degrees it turns in a tick at most.
    fn turn(self) -> f64 {
        match self {
            Kind::Seeker => 16.0,
            Kind::Great | Kind::Free => 7.0,
        }
    }
}

struct Hunter {
    kind: Kind,
    owner: u32,
    target: Option<u32>,
    dimension: String,
    at: V3,
    seen: u64,
    /// The way round what is between them, when it was looked for, and whether it lives longer for it.
    way: Vec<V3>,
    looked: u64,
    longer: bool,
    /// She let it off.
    let_off: bool,
}

#[derive(Default)]
struct State {
    now: u64,
    out: HashMap<u32, Hunter>,
    /// What each of them looked at last, and until when it is remembered.
    locks: HashMap<u128, (u32, u64)>,
    /// Ways looked for in this tick.
    searched: (u64, u32),
}

static STATE: LazyLock<Mutex<State>> = LazyLock::new(Default::default);

type Body = (u32, String, [[f64; 3]; 2]);

fn middle(b: &[[f64; 3]; 2]) -> V3 {
    (V3::from_array(b[0]) + V3::from_array(b[1])) * 0.5
}

fn dot(a: V3, b: V3) -> f64 {
    a.x * b.x + a.y * b.y + a.z * b.z
}

/// Whether one goes for a thing of `kind` by itself: no player and no one's doll.
fn prey(kind: &str) -> bool {
    kind != "minecraft:player" && kind != "minecraft:armor_stand" && !kind.starts_with("alice_dolls:")
}

/// What can be hunted from `at` going `way`, the nearest to its way first,
/// animals and villagers after all else.
fn before(bodies: &[Body], me: u32, at: V3, way: V3, range: f64, cos: f64) -> Vec<u32> {
    let mut all: Vec<(bool, f64, u32)> = bodies
        .iter()
        .filter(|(id, kind, _)| *id != me && prey(kind))
        .filter_map(|(id, kind, b)| {
            let to = middle(b) - at;
            let far = to.length();
            let along = dot(to, way) / far.max(1e-6);
            (far <= range && along >= cos).then_some((crate::passive(kind), along, *id))
        })
        .collect();
    all.sort_by(|a, b| a.0.cmp(&b.0).then(b.1.total_cmp(&a.1)));
    all.into_iter().map(|a| a.2).collect()
}

/// `way` turned toward `want` by `most` degrees at most.
fn turned(way: V3, want: V3, most: f64) -> V3 {
    let along = dot(want, way);
    let most = most.to_radians();
    if along >= most.cos() {
        return want;
    }
    let mut across = want - way * along;
    if across.length() < 1e-6 {
        across = if way.y.abs() < 0.9 { v3(0.0, 1.0, 0.0) - way * way.y } else { v3(1.0, 0.0, 0.0) - way * way.x };
    }
    (way * most.cos() + across.normalize() * most.sin()).normalize()
}

fn pays(host: &mut dyn ServerHost, p: &Caster, levels: f32) -> bool {
    if p.game_mode == 1 {
        return true;
    }
    if crate::gun::pay(host, p, levels) {
        crate::seiga::hunger(host, p, 1);
        return true;
    }
    if cooled(p.uuid, "ran_xp", Duration::from_secs(2)) {
        host.action_bar(p.uuid, Text::literal("Needs experience or VEXP"));
    }
    false
}

fn hunt(p: &Caster, kind: Kind, ids: &[u32], prey: &[u32]) {
    let Ok(mut s) = STATE.lock() else { return };
    let seen = s.now;
    for (i, id) in ids.iter().enumerate() {
        let target = (!prey.is_empty()).then(|| prey[i % prey.len()]);
        s.out.insert(*id, Hunter { kind, owner: p.entity_id as u32, target, dimension: p.dimension.clone(), at: V3::from_array(p.position), seen, way: Vec::new(), looked: 0, longer: false, let_off: false });
    }
}

/// What she looks at or did last, then what else is before her. A player is hunted alone.
fn chosen(host: &mut dyn ServerHost, p: &Caster, eye: V3, look: V3) -> Vec<u32> {
    let locked = STATE.lock().ok().and_then(|s| s.locks.get(&p.uuid).filter(|l| s.now < l.1).map(|l| l.0));
    let locked = crate::looked_at(host, p).or(locked);
    if let Some(id) = locked
        && host.entity(id).and_then(|e| e.kind(host)).is_some_and(|k| k.id(host) == "minecraft:player")
    {
        return vec![id];
    }
    let first = locked.or_else(|| crate::find_target(host, p).map(|t| t.0));
    let mut all = crate::bodies(host, &p.dimension);
    all.retain(|(id, kind, _)| crate::pet_owner(host, *id, kind).is_none());
    let rest = before(&all, p.entity_id as u32, eye, look, 40.0, 0.75);
    first.into_iter().chain(rest.into_iter().filter(|id| Some(*id) != first)).collect()
}

/// Shots `ids` of another of her sort run down what is before `p` as seekers do.
pub fn seek(host: &mut dyn ServerHost, p: &Caster, ids: &[u32]) {
    let eye = V3::from_array(p.position) + v3(0.0, f64::from(p.eye_height), 0.0);
    let prey = chosen(host, p, eye, angle(p.yaw, p.pitch));
    hunt(p, Kind::Seeker, ids, &prey);
}

/// The attack key.
pub fn seekers(host: &mut dyn ServerHost, p: &Caster) {
    if !cooled(p.uuid, "ran_seekers", Duration::from_millis(600)) || !pays(host, p, SEEKER_LEVELS) {
        return;
    }
    let look = angle(p.yaw, p.pitch);
    let eye = V3::from_array(p.position) + v3(0.0, f64::from(p.eye_height), 0.0);
    let prey = chosen(host, p, eye, look);
    let ids = crate::fire_now(&p.dimension, p.entity_id as u32, |f| {
        for i in 0..SEEKERS {
            let aside = (i as f32 - (SEEKERS - 1) as f32 / 2.0) * 26.0;
            let up = if i % 2 == 0 { 14.0 } else { 26.0 };
            let way = angle(p.yaw + aside, (p.pitch - up).max(-89.0));
            let d = shot_full(form::NEEDLE, if i % 2 == 0 { color::YELLOW } else { color::BLUE }, 0.4, SEEKER_DAMAGE, 0, 70, 0);
            f.shot(eye + way * 0.8, way, 0.0, 0.7, 1.3, 0.05, V3::ZERO, d);
        }
    });
    hunt(p, Kind::Seeker, &ids, &prey);
    sound(host, p, "minecraft:entity.fox.screech", 1.5);
}

/// Lets off her great ones that fly: whether there were any.
fn let_off(p: &Caster) -> bool {
    let Ok(mut s) = STATE.lock() else { return false };
    let mut any = false;
    for h in s.out.values_mut().filter(|h| h.kind != Kind::Seeker && h.owner == p.entity_id as u32 && !h.let_off) {
        h.let_off = true;
        any = true;
    }
    any
}

/// The use key: a great one, or it bursts if one flies.
pub fn great(host: &mut dyn ServerHost, p: &Caster) {
    if let_off(p) {
        sound(host, p, "minecraft:entity.firework_rocket.blast", 0.8);
        return;
    }
    if !cooled(p.uuid, "ran_great", Duration::from_millis(1500)) || !pays(host, p, GREAT_LEVELS) {
        return;
    }
    let look = angle(p.yaw, p.pitch);
    let eye = V3::from_array(p.position) + v3(0.0, f64::from(p.eye_height), 0.0);
    let free = p.sneaking;
    let prey = if free { Vec::new() } else { chosen(host, p, eye, look) };
    let ids = crate::fire_now(&p.dimension, p.entity_id as u32, |f| {
        let d = shot_full(form::BIG_LIGHT, color::YELLOW, 0.6, GREAT_DAMAGE, 0, 80, 0);
        f.shot(eye + look, look, 0.0, 0.45, 1.0, 0.03, V3::ZERO, d);
    });
    hunt(p, if free { Kind::Free } else { Kind::Great }, &ids, &prey);
    sound(host, p, "minecraft:entity.blaze.shoot", 0.7);
}

/// Before the shots of a level move: hers turn after what they hunt.
pub fn guide(host: &dyn ServerHost, dimension: &str, shots: &mut [Shot], bodies: &[Body]) {
    if STATE.lock().is_ok_and(|s| s.out.is_empty()) {
        return;
    }
    let level = host.level(dimension);
    // They go for no one's tamed animal.
    let wild: Vec<Body>;
    let tame = |(id, kind, _): &Body| crate::pet_owner(host, *id, kind).is_some();
    let bodies = if bodies.iter().any(tame) {
        wild = bodies.iter().filter(|b| !tame(b)).cloned().collect();
        &wild
    } else {
        bodies
    };
    steer(shots, bodies, &mut |c| level.and_then(|l| crate::block_id(host, l, c)).is_none_or(|b| crate::passable(&b)));
}

fn steer(shots: &mut [Shot], bodies: &[Body], look: &mut dyn FnMut([i32; 3]) -> bool) {
    let Ok(mut state) = STATE.lock() else { return };
    if state.out.is_empty() {
        return;
    }
    let State { now, out, searched, .. } = &mut *state;
    let now = *now;
    if searched.0 != now {
        *searched = (now, 0);
    }
    // Most of them look at the same blocks.
    let mut known: HashMap<[i32; 3], bool> = HashMap::new();
    let mut open = |c: [i32; 3]| *known.entry(c).or_insert_with(|| look(c));
    // What was found in this tick, for others close by that hunt the same.
    let mut ways: Vec<(u32, V3, Vec<V3>)> = Vec::new();
    for s in shots {
        let Some(h) = out.get_mut(&s.id) else { continue };
        h.seen = now;
        h.at = s.pos;
        if h.let_off {
            s.dead = true;
            continue;
        }
        let speed = s.speed();
        // Nobody is counted yet in the tick a level's first shot is fired.
        if h.kind == Kind::Free || bodies.is_empty() || speed < 1e-6 || s.count < 1 || (h.kind == Kind::Seeker && s.count < OUT) {
            continue;
        }
        let way = s.motion * (1.0 / speed);
        let mut found = h.target.and_then(|t| bodies.iter().find(|b| b.0 == t));
        if found.is_none() {
            h.target = before(bodies, h.owner, s.pos, way, SEES, SEES_COS).first().copied();
            h.way.clear();
            found = h.target.and_then(|t| bodies.iter().find(|b| b.0 == t));
        }
        let Some((id, _, b)) = found else { continue };
        let goal = middle(b);
        let far = (goal - s.pos).length();
        let direct = crate::way::clear(&mut open, s.pos, goal);
        if h.kind == Kind::Great && far < NEAR && direct {
            s.dead = true;
            continue;
        }
        if far < 1e-6 {
            continue;
        }
        let (mut aim, mut round) = (goal, false);
        if direct {
            h.way.clear();
        } else {
            if h.looked == 0 || now >= h.looked + ROUND_AGAIN {
                let shared = ways.iter().find(|(t, at, _)| t == id && (*at - s.pos).length() < 3.0 && crate::way::clear(&mut open, s.pos, *at));
                if let Some((_, at, w)) = shared {
                    h.way = std::iter::once(*at).chain(w.iter().copied()).collect();
                    h.looked = now.max(1);
                } else if searched.1 < ROUND_EACH_TICK {
                    searched.1 += 1;
                    h.looked = now.max(1);
                    if let Some(w) = crate::way::find(&mut open, s.pos, goal, ROUND_BLOCKS) {
                        ways.push((*id, s.pos, w.clone()));
                        h.way = w;
                    }
                }
            }
            // To the farthest corner of it in sight.
            if let Some(i) = h.way.iter().rposition(|p| crate::way::clear(&mut open, s.pos, *p)) {
                h.way.drain(..i);
                (aim, round) = (h.way[0], true);
            }
        }
        let to = aim - s.pos;
        let want = if to.length() < 1e-6 { way } else { to.normalize() };
        let mut new = turned(way, want, if round { ROUND_TURN } else { h.kind.turn() });
        let pace = if round { speed.min(ROUND_SPEED) } else { speed };
        // Not into a wall because it can't turn fast enough.
        if round && !open(crate::way::cell(s.pos + new * (pace + 0.1))) {
            new = want;
        }
        if round && !h.longer {
            h.longer = true;
            s.end += ROUND_LIFE;
            s.dirty = true;
        }
        if (new - way).length() > 0.002 || pace < speed {
            s.motion = new * pace;
            s.angle = new;
            s.dirty = true;
        }
    }
}

/// Each server tick: what she looks at with the card in her hand is remembered, and a great one that
/// is gone, however it went, bursts where it was.
pub fn tick(host: &mut dyn ServerHost) {
    let (gone, now): (Vec<Hunter>, u64) = {
        let Ok(mut s) = STATE.lock() else { return };
        s.now += 1;
        let now = s.now;
        s.locks.retain(|_, l| now < l.1);
        (s.out.extract_if(|_, h| now > h.seen + 2).map(|(_, h)| h).collect(), now)
    };
    for h in gone.into_iter().filter(|h| h.kind != Kind::Seeker) {
        crate::fire_now(&h.dimension, h.owner, |f| burst(f, h.at, h.let_off));
    }
    if now % 4 == 0 {
        for p in host.casters() {
            remember(host, &p, now);
        }
    }
}

fn remember(host: &mut dyn ServerHost, p: &Caster, now: u64) {
    let holds = [Hand::Main, Hand::Off].into_iter().any(|hand| (ItemPlace::PlayerHand { player: p.uuid, hand }).stack(host).is_some_and(|s| crate::moved::id(host, &s) == CARD));
    if !holds {
        return;
    }
    if let Some(id) = crate::looked_at(host, p) {
        let old = STATE.lock().ok().and_then(|mut s| s.locks.insert(p.uuid, (id, now + REMEMBERS)));
        if old.is_none_or(|(o, _)| o != id)
            && let Some(name) = host.entity(id).and_then(|e| e.name(host))
        {
            host.action_bar(p.uuid, Text::literal(format!("Tracking {name}")));
        }
        return;
    }
    // Too far off, gone or dead: no longer hers to hunt.
    let Some(id) = STATE.lock().ok().and_then(|s| s.locks.get(&p.uuid).map(|l| l.0)) else { return };
    let near = host.entity(id).filter(|e| host.living(*e).and_then(|l| l.health(host)).is_some_and(|h| h > 0.0)).and_then(|e| e.position(host))
        .is_some_and(|at| (V3::from_array(at) - V3::from_array(p.position)).length() <= REMEMBERS_REACH);
    if !near && let Ok(mut s) = STATE.lock() {
        s.locks.remove(&p.uuid);
    }
}

/// A ring of danmaku; let off by her, also down on what is under it.
fn burst(f: &mut crate::pattern::Fire<'_>, at: V3, let_off: bool) {
    let mut one = |i: usize, way: V3| {
        let tint = if i % 2 == 0 { color::YELLOW } else { color::BLUE };
        let d = shot_full(form::SMALL, tint, 0.3, BURST_DAMAGE, 0, 25, 0);
        f.shot(at, way, 0.0, 0.5, 0.9, 0.03, V3::ZERO, d);
    };
    for i in 0..BURST {
        one(i, angle(360.0 * i as f32 / BURST as f32, if i % 2 == 0 { -15.0 } else { 15.0 }));
    }
    if let_off {
        for i in 0..BURST {
            one(i, angle(360.0 * i as f32 / BURST as f32, if i % 2 == 0 { 40.0 } else { 65.0 }));
        }
    }
}

pub fn forget() {
    if let Ok(mut s) = STATE.lock() {
        s.out.clear();
        s.locks.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// They all steer by the one state.
    static TURN: Mutex<()> = Mutex::new(());
    use crate::pattern::Fire;
    use crate::vec::Rng;

    fn body(id: u32, kind: &str, at: V3) -> Body {
        (id, kind.into(), [(at - v3(0.3, 0.9, 0.3)).array(), (at + v3(0.3, 0.9, 0.3)).array()])
    }

    fn fired(id: u32, way: V3, data: crate::shot::ShotData) -> Shot {
        let (mut out, mut rng) = (Vec::new(), Rng::new(3));
        Fire { out: &mut out, rng: &mut rng }.shot(V3::ZERO, way, 0.0, 0.7, 1.3, 0.05, V3::ZERO, data);
        let mut s = out.pop().unwrap();
        s.id = id;
        s
    }

    fn hunter(kind: Kind, target: Option<u32>) -> Hunter {
        Hunter { kind, owner: 1, target, dimension: String::new(), at: V3::ZERO, seen: 0, way: Vec::new(), looked: 0, longer: false, let_off: false }
    }

    /// The nearest `s` comes to `at` while it flies.
    fn nearest(s: Shot, bodies: &[Body], at: V3) -> f64 {
        nearest_in(s, bodies, at, &mut |_| true)
    }

    /// The same among blocks, which end it.
    fn nearest_in(mut s: Shot, bodies: &[Body], at: V3, open: &mut dyn FnMut([i32; 3]) -> bool) -> f64 {
        let mut near = f64::MAX;
        loop {
            let mut one = [s];
            STATE.lock().unwrap().now += 1;
            steer(&mut one, bodies, open);
            [s] = one;
            if s.dead || !s.step() || !open(crate::way::cell(s.pos)) {
                return near.min((s.pos - at).length());
            }
            near = near.min((s.pos - at).length());
        }
    }

    #[test]
    fn they_run_down_what_they_hunt() {
        let _turn = TURN.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let at = v3(9.0, 3.0, 12.0);
        let all = [body(1, "minecraft:player", V3::ZERO), body(5, "minecraft:zombie", at), body(6, "minecraft:cow", v3(0.0, 0.0, 9.0))];
        let ahead = v3(0.0, 0.0, 1.0);
        STATE.lock().unwrap().out.insert(901, hunter(Kind::Seeker, Some(5)));
        STATE.lock().unwrap().out.insert(902, hunter(Kind::Seeker, None));
        STATE.lock().unwrap().out.insert(903, hunter(Kind::Great, Some(5)));
        let d = |f| shot_full(f, color::YELLOW, 0.4, 1.0, 0, 70, 0);
        assert!(nearest(fired(901, ahead, d(form::NEEDLE)), &all, at) < 0.9);
        assert!(nearest(fired(902, ahead, d(form::NEEDLE)), &all, at) < 0.9, "finds one by itself");
        assert!(nearest(fired(903, ahead, d(form::BIG_LIGHT)), &all, at) < NEAR);
        assert!(nearest(fired(904, ahead, d(form::NEEDLE)), &all, at) > 3.0, "others' fly on");
    }

    #[test]
    fn they_go_round_a_wall() {
        let _turn = TURN.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let at = v3(0.5, 1.5, 14.5);
        let all = [body(1, "minecraft:player", V3::ZERO), body(5, "minecraft:zombie", at)];
        let mut open = |c: [i32; 3]| !(c[2] == 7 && (-6..=6).contains(&c[0]) && c[1] < 5) && c[1] >= -1;
        let ahead = v3(0.0, 0.0, 1.0);
        STATE.lock().unwrap().out.insert(911, hunter(Kind::Seeker, Some(5)));
        STATE.lock().unwrap().out.insert(912, hunter(Kind::Great, Some(5)));
        STATE.lock().unwrap().out.insert(913, hunter(Kind::Free, Some(5)));
        let d = |f| shot_full(f, color::YELLOW, 0.4, 1.0, 0, 70, 0);
        assert!(nearest_in(fired(911, ahead, d(form::NEEDLE)), &all, at, &mut open) < 0.9);
        assert!(nearest_in(fired(912, ahead, d(form::BIG_LIGHT)), &all, at, &mut open) < NEAR);
        assert!(nearest_in(fired(913, ahead, d(form::BIG_LIGHT)), &all, at, &mut open) > 6.0, "straight into it");
    }

    #[test]
    fn they_leave_her_be_and_take_animals_last() {
        let _turn = TURN.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let all = [body(1, "minecraft:player", v3(0.0, 0.0, 2.0)), body(2, "minecraft:cow", v3(0.0, 0.0, 5.0)), body(3, "alice_dolls:doll", v3(0.0, 0.0, 6.0)), body(4, "minecraft:zombie", v3(2.0, 0.0, 6.0)), body(7, "minecraft:zombie", v3(0.0, 0.0, -6.0)), body(8, "minecraft:husk", v3(0.0, 0.0, 8.0))];
        assert_eq!(before(&all, 1, V3::ZERO, v3(0.0, 0.0, 1.0), 40.0, 0.75), vec![8, 4, 2]);
    }
}
