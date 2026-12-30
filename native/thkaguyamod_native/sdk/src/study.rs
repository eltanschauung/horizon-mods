//! Patchouli copies an enemy's spell card (Lunatic's Magic page asks with [`STUDY_TAG`]). With her
//! heart awake she studies whoever she looks at for a while: the card they declare is hers, or, if
//! they declare none, the danmaku they fire, shot for shot. Touhou Mobs says what its people do
//! while she wears [`STUDYING`] and their entity id; other mods' danmaku is seen as it flies.
//!
//! A sneaking use of her Grimoire (`tome`) then casts the copy, once, at full strength: at least
//! what a level 4 spell costs, more the stronger it is, and a share of a full heart's PE, nearly
//! all of it for the likes of classic Yukari's.

use std::collections::{HashMap, HashSet};
use std::sync::{LazyLock, Mutex};

use mod_api::{AttachmentCodec, AttachmentError, AttachmentType, Compound, Holder, ItemStack, ServerHost, Tag, Text};

use crate::items::{color, sound};
use crate::sdk::{Caster, SpellHost};
use crate::seiga::has_tag;
use crate::shot::{form, shot_full};
use crate::vec::{V3, angle, v3};

pub const STUDY_TAG: &str = "thkaguyamod.patchouli_study";
const STUDYING: &str = "thkaguyamod.studying.";
/// The card declared: its number, and `c` after it from a classic boss.
const CARD: &str = "thkaguyamod.studied_card.";
/// A shot fired: see [`Shot::told`].
const SHOT: &str = "thkaguyamod.studied_shot.";
const AWAKE_TAG: &str = "gensokyo_flight.heart_awake";

/// How long she watches, and how much of plain danmaku she takes from its first shot on.
const WATCH: u64 = 10 * 20;
const TAKES: u64 = 4 * 20;
const MOST: usize = 160;
/// How far off other mods' danmaku is looked for.
const NEAR: f64 = 24.0;

/// What a level 4 spell costs, and as much again at most for the strongest.
const LEVELS: f32 = 4.0;
/// Food points, likewise.
const FOOD: f32 = 2.0;

// ---- What was fired ----

/// One shot of a pattern: when, and where from and to as its shooter aimed (right, up, ahead).
#[derive(Clone, Debug, PartialEq)]
struct Shot {
    at: u32,
    form: u8,
    color: u8,
    size: f32,
    damage: f32,
    delay: i32,
    end: i32,
    from: V3,
    way: V3,
    first: f64,
    limit: f64,
    accel: f64,
    gravity: V3,
    axis: V3,
    turn: f32,
    turns: i32,
}

/// Right, up and ahead of one who aims along `f`.
fn frame(f: V3) -> [V3; 3] {
    let f = f.normalize();
    let flat = v3(-f.z, 0.0, f.x);
    let r = if flat.length() < 1e-6 { v3(1.0, 0.0, 0.0) } else { flat.normalize() };
    let u = v3(r.y * f.z - r.z * f.y, r.z * f.x - r.x * f.z, r.x * f.y - r.y * f.x);
    [r, u, f]
}

fn dot(a: V3, b: V3) -> f64 {
    a.x * b.x + a.y * b.y + a.z * b.z
}

fn into(b: &[V3; 3], v: V3) -> V3 {
    v3(dot(v, b[0]), dot(v, b[1]), dot(v, b[2]))
}

fn out_of(b: &[V3; 3], v: V3) -> V3 {
    b[0] * v.x + b[1] * v.y + b[2] * v.z
}

impl Shot {
    /// From Touhou Mobs' tag, in the world: form, colour, size, damage, delay, end, then where from,
    /// its way, its first speed, limit and gain, its pull, its axis, and its turn a tick until when.
    fn told(text: &str, at: u32) -> Option<Shot> {
        let n: Vec<f64> = text.split(',').map(|t| t.parse().ok().filter(|n: &f64| n.is_finite())).collect::<Option<_>>()?;
        Shot::of(&n, at)
    }

    fn of(n: &[f64], at: u32) -> Option<Shot> {
        let [f, c, size, damage, delay, end, px, py, pz, wx, wy, wz, first, limit, accel, gx, gy, gz, ax, ay, az, turn, turns] = *n else { return None };
        Some(Shot {
            at,
            form: f as u8 % 32,
            color: c as u8 % 16,
            size: size as f32,
            damage: damage as f32,
            delay: delay as i32,
            end: end as i32,
            from: v3(px, py, pz),
            way: v3(wx, wy, wz),
            first,
            limit,
            accel,
            gravity: v3(gx, gy, gz),
            axis: v3(ax, ay, az),
            turn: turn as f32,
            turns: turns as i32,
        })
    }

    fn text(&self) -> String {
        let mut s = format!("{},{},{},{:.2},{:.2},{},{}", self.at, self.form, self.color, self.size, self.damage, self.delay, self.end);
        for v in [self.from, self.way] {
            s += &format!(",{:.3},{:.3},{:.3}", v.x, v.y, v.z);
        }
        s += &format!(",{:.3},{:.3},{:.3}", self.first, self.limit, self.accel);
        for v in [self.gravity, self.axis] {
            s += &format!(",{:.3},{:.3},{:.3}", v.x, v.y, v.z);
        }
        s + &format!(",{:.2},{}", self.turn, self.turns)
    }

    fn read(text: &str) -> Option<Shot> {
        let (at, rest) = text.split_once(',')?;
        Shot::told(rest, at.parse().ok()?)
    }

    /// As one at `eye` who aims along `b`'s last sees it.
    fn seen(self, eye: V3, b: &[V3; 3]) -> Shot {
        let from = into(b, self.from - eye);
        // A boss fires from far out at times: hers starts by her.
        let from = if from.length() > 6.0 { from * (6.0 / from.length()) } else { from };
        Shot { from, way: into(b, self.way), axis: into(b, self.axis), ..self }
    }
}

// ---- What she has ----

#[derive(Clone, Debug, PartialEq)]
enum What {
    /// A card, by its item (without its namespace).
    Card(String),
    Danmaku(Vec<Shot>),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Copy {
    what: What,
    name: String,
    /// The share of a full heart's PE it takes.
    share: f32,
}

static HAS: AttachmentType<Option<Copy>> = AttachmentType {
    namespace: "thkaguyamod_native",
    name: "copied_card",
    default: || None,
    codec: Some(AttachmentCodec { encode, decode }),
    copy_on_death: true,
    sync: false,
};

fn encode(c: &Option<Copy>) -> Result<Compound, AttachmentError> {
    let Some(c) = c else { return Ok(Compound::default()) };
    let (kind, what) = match &c.what {
        What::Card(item) => ("card", item.clone()),
        What::Danmaku(shots) => ("shots", shots.iter().map(Shot::text).collect::<Vec<_>>().join(";")),
    };
    Ok([
        (kind.into(), Tag::String(what.as_str().into())),
        ("name".into(), Tag::String(c.name.as_str().into())),
        ("share".into(), Tag::Int((c.share * 1000.0) as i32)),
    ]
    .into())
}

fn decode(data: &Compound) -> Result<Option<Copy>, AttachmentError> {
    let text = |key: &str| match data.get(&key.into()) {
        Some(Tag::String(s)) => s.to_string().ok(),
        _ => None,
    };
    let what = match (text("card"), text("shots")) {
        (Some(item), _) => What::Card(item),
        (_, Some(shots)) => What::Danmaku(shots.split(';').filter_map(Shot::read).collect()),
        _ => return Ok(None),
    };
    let (Some(name), Some(Tag::Int(share))) = (text("name"), data.get(&"share".into())) else { return Err(AttachmentError::Decode) };
    Ok(Some(Copy { what, name, share: *share as f32 / 1000.0 }))
}

// ---- How strong it is ----

/// The least share for what one of `kind` does: classic bosses are far above the rest, Yukari most.
fn least(kind: &str) -> f32 {
    match kind {
        "thmobs:classic_yukari" | "thmobs:yukari" => 0.95,
        k if k.starts_with("thmobs:classic_") || k == "thmobs:yukari_great_doll" => 0.8,
        _ => 0.25,
    }
}

/// A card's share, by the level its item needs.
fn card_share(need: i32, kind: &str) -> f32 {
    (0.35 + 0.1 * need.max(1) as f32).min(0.9).max(least(kind))
}

/// Plain danmaku's, by the damage in all of it.
fn danmaku_share(shots: &[Shot], kind: &str) -> f32 {
    let all: f32 = shots.iter().map(|s| s.damage).sum();
    (0.25 + all / 800.0).min(0.75).max(least(kind))
}

/// How much more than the least a copy's other prices are: 1 to 2.
fn dearer(share: f32) -> f32 {
    1.0 + ((share - 0.25) / 0.7).clamp(0.0, 1.0)
}

// ---- Studying ----

struct Study {
    mob: u32,
    kind: String,
    name: String,
    since: u64,
    first: Option<u64>,
    shots: Vec<Shot>,
    /// Other mods' shots looked at already.
    seen: HashSet<u32>,
}

struct Play {
    who: u128,
    shots: Vec<Shot>,
    time: u32,
}

#[derive(Default)]
struct State {
    now: u64,
    studies: HashMap<u128, Study>,
    plays: Vec<Play>,
}

static STATE: LazyLock<Mutex<State>> = LazyLock::new(Default::default);

pub fn forget() {
    if let Ok(mut s) = STATE.lock() {
        *s = State::default();
    }
}

fn say(host: &mut dyn ServerHost, p: &Caster, text: String) {
    host.action_bar(p.uuid, Text::literal(text));
}

fn untag(host: &mut dyn ServerHost, me: u32) {
    let Some(e) = host.entity(me) else { return };
    for t in e.tags(host).unwrap_or_default().iter().filter(|t| t.starts_with(STUDYING) || t.starts_with(CARD) || t.starts_with(SHOT)) {
        let _ = e.remove_tag(host, t);
    }
}

fn begin(host: &mut dyn ServerHost, p: &Caster, now: u64) {
    let me = p.entity_id as u32;
    if p.game_mode != 1 && !p.free && !has_tag(host, me, AWAKE_TAG) {
        return say(host, p, "Copying a spell card needs an awake heart".into());
    }
    let Some((mob, _)) = crate::find_target(host, p) else {
        return say(host, p, "Look at an enemy to study it".into());
    };
    let Some(e) = host.entity(mob) else { return };
    let kind = e.kind(host).map(|k| k.id(host)).unwrap_or_default();
    let name = e.name(host).unwrap_or_else(|| "it".into());
    untag(host, me);
    if let Some(e) = host.entity(me) {
        let _ = e.add_tag(host, &format!("{STUDYING}{mob}"));
    }
    say(host, p, format!("Studying {name}: stay close until it attacks"));
    sound(host, p, "minecraft:item.book.page_turn", 0.8);
    if let Ok(mut s) = STATE.lock() {
        s.studies.insert(p.uuid, Study { mob, kind, name, since: now, first: None, shots: Vec::new(), seen: HashSet::new() });
    }
}

/// Our form for another mod's bullet.
fn form_of(kind: &str) -> u8 {
    let name = kind.split(':').next_back().unwrap_or(kind);
    [("kunai", form::KUNAI), ("star", form::STAR), ("amulet", form::AMULET), ("bubble", form::BIG), ("pellet", form::SMALL), ("circle", form::CIRCLE)]
        .into_iter()
        .find(|(k, _)| name.contains(k))
        .map_or(form::MEDIUM, |(_, f)| f)
}

/// Our colour nearest to `rgb`.
fn color_of(rgb: i32) -> u8 {
    const OURS: [(u8, [i32; 3]); 8] = [
        (color::RED, [255, 0, 0]),
        (color::BLUE, [0, 0, 255]),
        (color::GREEN, [0, 255, 0]),
        (color::YELLOW, [255, 255, 0]),
        (color::PURPLE, [160, 0, 255]),
        (color::AQUA, [0, 255, 255]),
        (color::ORANGE, [255, 140, 0]),
        (color::WHITE, [255, 255, 255]),
    ];
    let c = [rgb >> 16 & 255, rgb >> 8 & 255, rgb & 255];
    OURS.into_iter().min_by_key(|(_, o)| (0..3).map(|i| (o[i] - c[i]).pow(2)).sum::<i32>()).map_or(color::WHITE, |o| o.0)
}

/// What a bullet of Arcadian Dream carries: its power and colour.
fn carried(stack: &ItemStack) -> Option<(f32, i32)> {
    let Some(Tag::Compound(c)) = stack.components()?.as_nbt().get(&"minecraft:custom_data".into()) else { return None };
    let Some(Tag::Compound(c)) = c.get(&"arcadiandream".into()) else { return None };
    let number = |key: &str| match c.get(&key.into()) {
        Some(Tag::Int(n)) => Some(f64::from(*n)),
        Some(Tag::Long(n)) => Some(*n as f64),
        Some(Tag::Float(n)) => Some(f64::from(f32::from_bits(*n))),
        Some(Tag::Double(n)) => Some(f64::from_bits(*n)),
        _ => None,
    };
    Some((number("power").unwrap_or(3.0).clamp(0.5, 20.0) as f32, number("color").unwrap_or(f64::from(0xff0000)) as i32))
}

/// The other mods' danmaku `study`'s enemy has in the air that wasn't seen before.
fn flying(host: &dyn ServerHost, p: &Caster, study: &mut Study, eye: V3, at: u32) -> Vec<Shot> {
    let mut out = Vec::new();
    for b in crate::foreign::near(host, &p.dimension, eye, NEAR, p.entity_id as u32) {
        if b.owner != Some(study.mob) || !study.seen.insert(b.entity.id()) {
            continue;
        }
        let kind = b.entity.kind(host).map(|k| k.id(host)).unwrap_or_default();
        let (power, tint) = host.projectile(b.entity).and_then(|s| s.carried_item(host)).and_then(|s| carried(&s)).unwrap_or((4.0, 0xffffff));
        let speed = b.motion.length();
        if speed < 1e-3 {
            continue;
        }
        let f = form_of(&kind);
        let mut n = vec![f64::from(f), f64::from(color_of(tint)), f64::from(crate::shot::SIZE[usize::from(f)]), f64::from(power), 0.0, 80.0];
        n.extend(eye.array());
        n.extend(b.motion.normalize().array());
        n.extend([speed, speed, 0.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 9999.0]);
        out.extend(Shot::of(&n, at));
    }
    out
}

fn learned(host: &mut dyn ServerHost, p: &Caster, copy: Copy) {
    untag(host, p.entity_id as u32);
    let (name, share) = (copy.name.clone(), copy.share);
    if HAS.set(host, Holder::Player(p.uuid), Some(copy)).is_err() {
        return;
    }
    say(host, p, format!("Copied {name}: sneak and use the Grimoire to cast it ({:.0}% of your PE)", share * 100.0));
    sound(host, p, "minecraft:block.enchantment_table.use", 1.0);
}

/// One tick of `p`'s study: whether it goes on.
fn study(host: &mut dyn ServerHost, p: &Caster, s: &mut Study, now: u64) -> bool {
    let me = p.entity_id as u32;
    let tags = host.entity(me).and_then(|e| e.tags(host)).unwrap_or_default();
    let mut card = crate::casting(s.mob);
    let mut told = Vec::new();
    for t in tags.iter() {
        if let Some(n) = t.strip_prefix(CARD) {
            card = card.or_else(|| crate::card_numbered(n.trim_end_matches('c').parse().ok()?));
        } else if let Some(n) = t.strip_prefix(SHOT) {
            told.push(n.to_owned());
        } else {
            continue;
        }
        if let Some(e) = host.entity(me) {
            let _ = e.remove_tag(host, t);
        }
    }
    if let Some((item, name, need)) = card {
        learned(host, p, Copy { share: card_share(need, &s.kind), what: What::Card(item.to_owned()), name: name.to_owned() });
        return false;
    }
    let there = host.entity(s.mob).and_then(|e| Some((V3::from_array(e.position(host)?), e.eye_height(host).unwrap_or(1.5))));
    if let Some((at, tall)) = there {
        let eye = at + v3(0.0, tall, 0.0);
        let her = V3::from_array(p.position) + v3(0.0, f64::from(p.eye_height) * 0.6, 0.0);
        let aim = her - eye;
        let b = frame(if aim.length() > 1e-6 { aim } else { v3(0.0, 0.0, 1.0) });
        let when = now - s.first.unwrap_or(now);
        if when <= TAKES {
            let mut new: Vec<Shot> = told.iter().filter_map(|t| Shot::told(t, when as u32)).collect();
            new.extend(flying(host, p, s, eye, when as u32));
            if !new.is_empty() {
                s.first.get_or_insert(now);
            }
            let room = MOST.saturating_sub(s.shots.len());
            s.shots.extend(new.into_iter().take(room).map(|n| n.seen(eye, &b)));
        }
    }
    if there.is_some() && now < s.since + WATCH {
        return true;
    }
    if s.shots.is_empty() {
        untag(host, me);
        say(host, p, format!("{} showed nothing to copy", s.name));
    } else {
        let shots = std::mem::take(&mut s.shots);
        learned(host, p, Copy { share: danmaku_share(&shots, &s.kind), name: format!("{}'s danmaku", s.name), what: What::Danmaku(shots) });
    }
    false
}

/// Each server tick.
pub fn tick(host: &mut dyn ServerHost) {
    let (now, mut studies, mut plays) = {
        let Ok(mut s) = STATE.lock() else { return };
        s.now += 1;
        (s.now, std::mem::take(&mut s.studies), std::mem::take(&mut s.plays))
    };
    let casters = host.casters();
    for p in &casters {
        let me = p.entity_id as u32;
        if let Some(s) = studies.get_mut(&p.uuid)
            && (p.health <= 0.0 || !study(host, p, s, now))
        {
            studies.remove(&p.uuid);
        }
        for play in plays.iter_mut().filter(|play| play.who == p.uuid && p.health > 0.0) {
            let b = frame(angle(p.yaw, p.pitch));
            let eye = V3::from_array(p.position) + v3(0.0, f64::from(p.eye_height) - 0.15, 0.0);
            let due: Vec<&Shot> = play.shots.iter().filter(|s| s.at == play.time).collect();
            if !due.is_empty() {
                crate::fire_now(&p.dimension, me, |f| {
                    for s in &due {
                        let d = shot_full(s.form, s.color, s.size, s.damage, s.delay, s.end, 0);
                        f.shot_turning(eye + out_of(&b, s.from), out_of(&b, s.way), 0.0, out_of(&b, s.axis), s.turn, s.turns, s.first, s.limit, s.accel, s.gravity, d);
                    }
                });
                sound(host, p, "minecraft:entity.evoker.cast_spell", 1.6);
            }
        }
    }
    studies.retain(|who, _| casters.iter().any(|p| p.uuid == *who));
    for play in &mut plays {
        play.time += 1;
    }
    plays.retain(|p| p.shots.iter().any(|s| s.at >= p.time) && casters.iter().any(|c| c.uuid == p.who && c.health > 0.0));
    if let Ok(mut s) = STATE.lock() {
        s.studies = studies;
        s.plays.extend(plays);
    }
    for p in &casters {
        let me = p.entity_id as u32;
        if has_tag(host, me, STUDY_TAG) {
            if let Some(e) = host.entity(me) {
                let _ = e.remove_tag(host, STUDY_TAG);
            }
            begin(host, p, now);
        }
    }
}

// ---- Casting it ----

/// What `p` has copied and not cast yet.
pub fn held(host: &mut dyn ServerHost, p: &Caster) -> Option<Copy> {
    HAS.get_existing(host, Holder::Player(p.uuid)).ok().flatten().flatten()
}

/// Casts `copy`, if she can pay: whether it was cast. Her Grimoire's enchantments take `cut` off.
pub fn cast(host: &mut dyn ServerHost, p: &Caster, copy: Copy, cut: f32) -> bool {
    let me = p.entity_id as u32;
    let creative = p.free || p.game_mode == 1;
    let pe = (crate::tome::pe_full(host, me) * copy.share).floor();
    let levels = LEVELS * dearer(copy.share) * cut;
    if !creative {
        if !has_tag(host, me, AWAKE_TAG) {
            say(host, p, "Casting a copied card needs an awake heart".into());
            return false;
        }
        if (crate::tome::pe_now(host, me) as f32) < pe {
            say(host, p, format!("{} needs {pe:.0} PE", copy.name));
            return false;
        }
    }
    if crate::declared(p.uuid) || STATE.lock().is_ok_and(|s| s.plays.iter().any(|play| play.who == p.uuid)) {
        say(host, p, "A spell card is already declared".into());
        return false;
    }
    if !crate::seiga::pay_levels(host, p, (levels * 20.0).ceil() as u32, levels) {
        say(host, p, format!("{} needs {levels:.1} levels, or twice that of VEXP", copy.name));
        return false;
    }
    if !creative {
        crate::seiga::hunger(host, p, (FOOD * dearer(copy.share) * cut * 8.0).ceil() as i32);
        if let Some(e) = host.entity(me) {
            let _ = e.add_tag(host, &format!("gensokyo_flight.pe_cost.{:.0}", pe * 10.0));
        }
    }
    match copy.what {
        What::Card(item) => {
            crate::copied_cast(host, p, &item);
        }
        What::Danmaku(shots) => {
            if let Ok(mut s) = STATE.lock() {
                s.plays.push(Play { who: p.uuid, shots, time: 0 });
            }
        }
    }
    let _ = HAS.set(host, Holder::Player(p.uuid), None);
    say(host, p, if creative { format!("{}!", copy.name) } else { format!("{}! {pe:.0} PE, {levels:.1} levels", copy.name) });
    sound(host, p, "minecraft:entity.illusioner.cast_spell", 0.8);
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    const TOLD: &str = "13,5,0.3,6,2,60,10,65,10,0,0,1,0.3,0.5,0.01,0,-0.02,0,0,1,0,3.5,40";

    #[test]
    fn a_shot_is_told_kept_and_read_back() {
        let s = Shot::told(TOLD, 7).unwrap();
        assert_eq!((s.at, s.form, s.color, s.damage, s.delay, s.end, s.turns), (7, 13, 5, 6.0, 2, 60, 40));
        assert_eq!(Shot::read(&s.text()), Some(s.clone()));
        assert!(Shot::told("1,2,3", 0).is_none() && Shot::told(&TOLD.replace("0.3", "NaN"), 0).is_none());
        for what in [What::Danmaku(vec![s.clone(), s]), What::Card("spell_card_master_spark".into())] {
            let c = Some(Copy { what, name: "x".into(), share: 0.5 });
            assert_eq!(decode(&encode(&c).unwrap()).unwrap(), c);
        }
        assert_eq!(decode(&encode(&None).unwrap()).unwrap(), None);
    }

    #[test]
    fn what_was_aimed_at_her_goes_where_she_looks() {
        // One east of her fires straight at her, from a block above its eyes.
        let eye = v3(10.0, 65.0, 0.0);
        let b = frame(v3(-1.0, 0.0, 0.0));
        let mut n: Vec<f64> = TOLD.split(',').map(|t| t.parse().unwrap()).collect();
        n[6..12].copy_from_slice(&[10.0, 66.0, 0.0, -1.0, 0.0, 0.0]);
        let s = Shot::of(&n, 0).unwrap().seen(eye, &b);
        for look in [v3(0.0, 0.0, 1.0), v3(0.6, 0.0, 0.8), v3(0.0, 0.6, 0.8)] {
            let c = frame(look);
            assert!((out_of(&c, s.way) - look).length() < 1e-6);
            assert!((out_of(&c, s.from) - c[1]).length() < 1e-6 && c[1].y > 0.0);
        }
        // What went to her side goes to the same side.
        let side = into(&b, v3(0.0, 0.0, 1.0));
        let turned = out_of(&frame(v3(1.0, 0.0, 0.0)), side);
        assert!((turned - v3(0.0, 0.0, -1.0)).length() < 1e-6, "{turned:?}");
    }

    #[test]
    fn the_strongest_nearly_empty_her_heart() {
        assert_eq!(card_share(4, "thmobs:classic_yukari"), 0.95);
        assert!(card_share(1, "thmobs:cirno") < 0.5 && card_share(1, "thmobs:classic_marisa") == 0.8);
        assert!(card_share(5, "thmobs:x") > card_share(3, "thmobs:x"));
        let s = Shot::told(TOLD, 0).unwrap();
        let weak = danmaku_share(&vec![s.clone(); 5], "arcadiandream:red_fairy");
        assert!(weak < 0.3 && danmaku_share(&vec![s; 160], "arcadiandream:red_fairy") == 0.75);
        assert!((dearer(0.25), dearer(0.95)) == (1.0, 2.0));
    }

    #[test]
    fn every_card_touhou_mobs_declares_is_known() {
        for n in [2, 3, 4, 9, 13, 17, 18, 24, 29, 0, 1, 5, 8, 10, 12, 14, 16, 19, 25, 28, 34, 35, 40, 1300, 1302, 1303] {
            let (item, name, _) = crate::card_numbered(n).unwrap_or_else(|| panic!("{n}"));
            assert!(crate::script_of(&format!("thkaguyamod:{item}")).is_some_and(|s| s.0 == name), "{n} {item}");
        }
        assert!(crate::card_numbered(1303).unwrap().1.contains("Mesh of Light"));
        assert!(crate::card_numbered(77).is_none());
    }

    #[test]
    fn colours_and_shapes_are_the_nearest() {
        assert_eq!(color_of(0xff0000), color::RED);
        assert_eq!(color_of(0x10f0ff), color::AQUA);
        assert_eq!(form_of("arcadiandream:kunai_bullet"), form::KUNAI);
        assert_eq!(form_of("other:thing"), form::MEDIUM);
    }
}
