//! Yoshika's Poison Raze (Lunatic's Magic page asks for it with [`FIRE_TAG`]): a fan of claws that
//! turns who it hits into a zombie for a while. A villager becomes a zombie villager that follows her
//! and fights for her, as Seiga's jiang shi do; all it was is kept with it, and it comes back so when
//! its time is up or it falls. A player stays who they are, and gets [`ZOMBIE_TAG`]: Lunatic gives
//! whoever has it Yoshika's own ways.

use std::collections::{HashMap, HashSet};
use std::sync::{LazyLock, Mutex};

use mod_api::{AttachmentCodec, AttachmentError, AttachmentType, Compound, Holder, ServerHost, Tag, Text};

use crate::items::{color, sound};
use crate::sdk::{Caster, SpellHost};
use crate::seiga::{OWNER_TAG, RAISED_TAG, has_tag, hunger, pay_levels, spell_boost};
use crate::shot::{form, shot_full};
use crate::vec::{V3, angle, v3};

pub const FIRE_TAG: &str = "thkaguyamod.yoshika_fire";
pub const ZOMBIE_TAG: &str = "thkaguyamod.zombie";
/// On a zombie villager that is a villager again when its time is up.
pub const TURNED_TAG: &str = "thkaguyamod.turned";
const VILLAGER: &str = "minecraft:villager";
/// What each she turns becomes until it is itself again. The first two walk and fight as zombies.
const FORMS: [(&str, &str); 11] = [
    (VILLAGER, ZOMBIE_VILLAGER),
    ("minecraft:wandering_trader", ZOMBIE_VILLAGER),
    ("minecraft:horse", "minecraft:zombie_horse"),
    ("minecraft:donkey", "minecraft:zombie_horse"),
    ("minecraft:mule", "minecraft:zombie_horse"),
    ("minecraft:camel", "minecraft:camel_husk"),
    ("minecraft:nautilus", "minecraft:zombie_nautilus"),
    ("minecraft:pig", "minecraft:zombified_piglin"),
    ("minecraft:piglin", "minecraft:zombified_piglin"),
    ("minecraft:piglin_brute", "minecraft:zombified_piglin"),
    ("minecraft:hoglin", "minecraft:zoglin"),
];
const ZOMBIE_VILLAGER: &str = "minecraft:zombie_villager";
/// What a turned one hits for: four times a zombie's own.
pub const BITE: f64 = 12.0;

fn form_of(kind: &str) -> Option<&'static str> {
    FORMS.iter().find(|f| f.0 == kind).map(|f| f.1)
}

/// Whether `kind` is a turned one that has no blow of its own: `seiga` has it charge its foe.
pub fn charges(kind: &str) -> bool {
    matches!(kind, "minecraft:zombie_horse" | "minecraft:camel_husk" | "minecraft:zombie_nautilus")
}

const SHOTS: i32 = 5;
const SPREAD: f32 = 8.0;
const DAMAGE: f32 = 3.0;
/// Two fifths of a level of experience, or twice that of VEXP first; and a food point.
const TENTHS: u32 = 8;
const LEVELS: f32 = 0.4;
const HUNGER: i32 = 8;
const REST: u64 = 20 * 20;
/// How long either stays a zombie.
const LASTS: u64 = 60 * 20;
const MOST: usize = 6;

/// What a turned one was, and the game time it is that again.
#[derive(Clone, Debug, PartialEq)]
struct Was {
    until: i64,
    kind: String,
    villager: Compound,
}

static WAS: AttachmentType<Option<Was>> = AttachmentType {
    namespace: "thkaguyamod_native",
    name: "turned_villager",
    default: || None,
    codec: Some(AttachmentCodec { encode, decode }),
    copy_on_death: false,
    sync: false,
};

fn encode(w: &Option<Was>) -> Result<Compound, AttachmentError> {
    Ok(w.as_ref().map(|w| [("until".into(), Tag::Long(w.until)), ("kind".into(), Tag::String(w.kind.as_str().into())), ("villager".into(), Tag::Compound(w.villager.clone()))].into()).unwrap_or_default())
}

fn decode(data: &Compound) -> Result<Option<Was>, AttachmentError> {
    match (data.get(&"until".into()), data.get(&"villager".into())) {
        (Some(Tag::Long(until)), Some(Tag::Compound(v))) => {
            // One saved before there were others was a villager.
            let kind = match data.get(&"kind".into()) {
                Some(Tag::String(k)) => k.to_string().map_err(|_| AttachmentError::Decode)?,
                _ => VILLAGER.to_owned(),
            };
            Ok(Some(Was { until: *until, kind, villager: v.clone() }))
        }
        (None, None) => Ok(None),
        _ => Err(AttachmentError::Decode),
    }
}

#[derive(Default)]
struct State {
    now: u64,
    ours: HashSet<u32>,
    ready: HashMap<u128, u64>,
    /// Who struck whom since the last tick, and whether it was a player.
    hits: Vec<(u32, u32, bool)>,
    /// Turned villagers that are loaded.
    turned: HashSet<u32>,
    players: HashMap<u128, u64>,
}

static STATE: LazyLock<Mutex<State>> = LazyLock::new(Default::default);

fn ours(shot: u32) -> bool {
    STATE.lock().is_ok_and(|s| s.ours.contains(&shot))
}

/// Whether `shot` is hers and `kind` one it turns though danmaku passes it by.
pub fn touches(shot: u32, kind: &str) -> bool {
    form_of(kind).is_some() && ours(shot)
}

/// A shot landed.
pub fn hit(shot: u32, owner: u32, victim: u32, kind: &str) {
    let player = kind == "minecraft:player";
    if (player || form_of(kind).is_some())
        && victim != owner
        && ours(shot)
        && let Ok(mut s) = STATE.lock()
    {
        s.hits.push((owner, victim, player));
    }
}

fn fire(host: &mut dyn ServerHost, p: &Caster, now: u64) {
    let wait = STATE.lock().ok().and_then(|s| s.ready.get(&p.uuid).copied()).unwrap_or(0);
    if now < wait && !p.rested {
        host.action_bar(p.uuid, Text::literal(format!("Poison Raze recharging: {}s", (wait - now).div_ceil(20))));
        return;
    }
    if !pay_levels(host, p, TENTHS, LEVELS) {
        host.action_bar(p.uuid, Text::literal("Needs experience or VEXP"));
        return;
    }
    if p.game_mode != 1 {
        hunger(host, p, HUNGER);
    }
    let me = p.entity_id as u32;
    let damage = DAMAGE * spell_boost(host, me);
    let from = V3::from_array(p.position) + v3(0.0, f64::from(p.eye_height), 0.0) + angle(p.yaw, p.pitch) * 0.8;
    let ids = crate::fire_now(&p.dimension, me, |f| {
        for i in 0..SHOTS {
            let c = if i % 2 == 0 { color::PURPLE } else { color::GREEN };
            let d = shot_full(form::CRYSTAL, c, 0.4, damage, 0, 50, 0);
            f.shot(from, angle(p.yaw + (i - SHOTS / 2) as f32 * SPREAD, p.pitch), 0.0, 1.3, 1.3, 0.0, V3::ZERO, d);
        }
    });
    if let Ok(mut s) = STATE.lock() {
        if s.ours.len() > 4096 {
            s.ours.clear();
        }
        s.ours.extend(ids);
        if p.game_mode != 1 {
            s.ready.insert(p.uuid, now + REST);
        }
    }
    sound(host, p, "minecraft:entity.zombie_villager.cure", 1.6);
}

/// The zombie made from `was`: as young as it, and far stronger than others.
fn zombie_of(was: &Compound) -> Compound {
    let mut out: Compound = [("PersistenceRequired".into(), Tag::Byte(1)), ("CanPickUpLoot".into(), Tag::Byte(0))].into();
    let bite: Compound = [("id".into(), Tag::String("minecraft:attack_damage".into())), ("base".into(), Tag::Double(BITE.to_bits()))].into();
    out.insert("attributes".into(), Tag::List(vec![Tag::Compound(bite)]));
    if child(was) {
        out.insert("IsBaby".into(), Tag::Byte(1));
        // A foal has an age as it did.
        out.insert("Age".into(), Tag::Int(-24000));
    }
    for key in ["VillagerData", "CustomName"] {
        if let Some(v) = was.get(&key.into()) {
            out.insert(key.into(), v.clone());
        }
    }
    out
}

fn child(was: &Compound) -> bool {
    matches!(was.get(&"Age".into()), Some(Tag::Int(n)) if *n < 0) || matches!(was.get(&"IsBaby".into()), Some(Tag::Byte(n)) if *n != 0)
}

fn turn_villager(host: &mut dyn ServerHost, p: &Caster, id: u32) {
    let Some(e) = host.entity(id) else { return };
    let held = STATE.lock().map(|s| s.turned.iter().copied().collect::<Vec<_>>()).unwrap_or_default();
    let mine = format!("{OWNER_TAG}{:x}", p.uuid);
    if held.into_iter().filter(|z| has_tag(host, *z, &mine)).count() >= MOST {
        host.action_bar(p.uuid, Text::literal(format!("You can't hold more than {MOST} zombies")));
        return;
    }
    let Some(kind) = e.kind(host).map(|k| k.id(host).to_string()) else { return };
    let Some(form) = form_of(&kind) else { return };
    let alive = host.living(e).and_then(|l| l.health(host)).is_some_and(|h| h > 0.0);
    let (Some(at), Some(level), Some(was)) = (e.position(host), host.level(&p.dimension), e.nbt(host)) else { return };
    let Some(time) = level.game_time(host) else { return };
    if !alive {
        return;
    }
    let Some(new) = host.summon(&p.dimension, form, at, zombie_of(&was)) else { return };
    // The villager goes only once all it was is safe with the zombie.
    let kept = Was { until: time + LASTS as i64, kind, villager: was };
    let safe = WAS.set(host, Holder::Entity(new), Some(kept.clone())).is_ok() && WAS.get_existing(host, Holder::Entity(new)).ok().flatten().flatten() == Some(kept);
    let done = safe && host.entity(id).is_some_and(|e| e.discard(host));
    let Some(z) = host.entity(new) else { return };
    if !done {
        let _ = WAS.set(host, Holder::Entity(new), None);
        let _ = z.discard(host);
        return;
    }
    for tag in [TURNED_TAG, RAISED_TAG, &mine] {
        let _ = z.add_tag(host, tag);
    }
    if let Ok(mut s) = STATE.lock() {
        s.turned.insert(new);
    }
    level.play_sound(host, "minecraft:entity.zombie.infect", at, mod_api::SoundSource::Players, 1.0, 1.0);
}

/// The villager `zombie` was, where it is: true when it is back.
fn give_back(host: &mut dyn ServerHost, zombie: u32, was: &Was) -> bool {
    let Some(e) = host.entity(zombie) else { return false };
    let (Some(at), Some(level)) = (e.position(host), e.level(host)) else { return false };
    let dimension = level.dimension_id().to_owned();
    let mut villager = was.villager.clone();
    // What placed it where it was, and how it moved then, is not kept.
    for key in ["Pos", "Motion", "fall_distance", "FallDistance", "Fire", "Air", "HurtTime", "DeathTime", "SleepingX", "SleepingY", "SleepingZ", "sleeping_pos", "Passengers"] {
        villager.remove(&key.into());
    }
    if host.summon(&dimension, &was.kind, at, villager).is_none() {
        return false;
    }
    let _ = WAS.set(host, Holder::Entity(zombie), None);
    level.play_sound(host, "minecraft:entity.zombie_villager.converted", at, mod_api::SoundSource::Players, 0.7, 1.2);
    true
}

/// A turned villager falls as a zombie: the villager itself gets up again.
pub fn died(host: &mut dyn ServerHost, id: u32) {
    if !has_tag(host, id, TURNED_TAG) {
        return;
    }
    if let Some(was) = WAS.get_existing(host, Holder::Entity(id)).ok().flatten().flatten() {
        give_back(host, id, &was);
    }
}

/// An entity comes in: a turned villager is minded again.
pub fn joined(host: &dyn ServerHost, id: u32) {
    if has_tag(host, id, TURNED_TAG)
        && let Ok(mut s) = STATE.lock()
    {
        s.turned.insert(id);
    }
}

/// Each server tick.
pub fn tick(host: &mut dyn ServerHost) {
    let casters = host.casters();
    let (now, hits) = {
        let Ok(mut s) = STATE.lock() else { return };
        s.now += 1;
        (s.now, std::mem::take(&mut s.hits))
    };
    for p in &casters {
        let me = p.entity_id as u32;
        if has_tag(host, me, FIRE_TAG) {
            if let Some(e) = host.entity(me) {
                let _ = e.remove_tag(host, FIRE_TAG);
            }
            fire(host, p, now);
        }
        let until = STATE.lock().ok().and_then(|s| s.players.get(&p.uuid).copied());
        let over = until.is_some_and(|t| now >= t || p.health <= 0.0);
        if over && let Ok(mut s) = STATE.lock() {
            s.players.remove(&p.uuid);
        }
        // The tag stays on a body saved while it was one.
        if (over || until.is_none()) && has_tag(host, me, ZOMBIE_TAG) {
            if let Some(e) = host.entity(me) {
                let _ = e.remove_tag(host, ZOMBIE_TAG);
            }
            host.action_bar(p.uuid, Text::literal("You are yourself again"));
        }
    }
    let mut struck = HashSet::new();
    for (owner, victim, player) in hits {
        let Some(p) = casters.iter().find(|p| p.entity_id as u32 == owner).filter(|_| struck.insert(victim)) else { continue };
        if !player {
            turn_villager(host, p, victim);
        } else if let Some(v) = casters.iter().find(|v| v.entity_id as u32 == victim && v.health > 0.0) {
            if let Ok(mut s) = STATE.lock() {
                s.players.insert(v.uuid, now + LASTS);
            }
            if let Some(e) = host.entity(victim) {
                let _ = e.add_tag(host, ZOMBIE_TAG);
            }
            sound(host, v, "minecraft:entity.zombie.infect", 1.0);
            host.action_bar(v.uuid, Text::literal("You are a zombie for a minute"));
        }
    }
    if now % 20 != 0 {
        return;
    }
    let turned: Vec<u32> = STATE.lock().map(|s| s.turned.iter().copied().collect()).unwrap_or_default();
    for id in turned {
        let e = host.entity(id);
        let was = e.and_then(|_| WAS.get_existing(host, Holder::Entity(id)).ok().flatten().flatten());
        let (Some(e), Some(was)) = (e, was) else {
            if let Ok(mut s) = STATE.lock() {
                s.turned.remove(&id);
            }
            continue;
        };
        let up = e.level(host).and_then(|l| l.game_time(host)).is_some_and(|t| t >= was.until);
        if up && give_back(host, id, &was) {
            let _ = e.discard(host);
        }
    }
}

pub fn forget() {
    if let Ok(mut s) = STATE.lock() {
        *s = State::default();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn farmer() -> Compound {
        let data: Compound = [("profession".into(), Tag::String("minecraft:farmer".into())), ("level".into(), Tag::Int(4))].into();
        [("VillagerData".into(), Tag::Compound(data)), ("Xp".into(), Tag::Int(120)), ("Age".into(), Tag::Int(0))].into()
    }

    #[test]
    fn a_villager_is_kept_whole_through_a_save() {
        let was = Some(Was { until: 123_456, kind: "minecraft:camel".into(), villager: farmer() });
        assert_eq!(decode(&encode(&was).unwrap()).unwrap(), was);
        assert_eq!(decode(&encode(&None).unwrap()).unwrap(), None);
        let old = [("until".into(), Tag::Long(5)), ("villager".into(), Tag::Compound(farmer()))].into();
        assert_eq!(decode(&old).unwrap().unwrap().kind, VILLAGER);
    }

    #[test]
    fn a_zombie_looks_like_the_villager_it_was() {
        let z = zombie_of(&farmer());
        assert_eq!(z.get(&"VillagerData".into()), farmer().get(&"VillagerData".into()));
        assert!(z.get(&"Xp".into()).is_none());
        assert!(!child(&farmer()));
        let young: Compound = [("Age".into(), Tag::Int(-400))].into();
        assert!(child(&young) && zombie_of(&young).get(&"IsBaby".into()).is_some());
        assert!(z.get(&"IsBaby".into()).is_none() && z.get(&"attributes".into()).is_some());
    }

    #[test]
    fn only_her_shots_touch_villagers() {
        STATE.lock().unwrap().ours.insert(77_001);
        assert!(touches(77_001, VILLAGER));
        assert!(touches(77_001, "minecraft:horse") && touches(77_001, "minecraft:wandering_trader"));
        assert!(!touches(77_001, "minecraft:cow"));
        assert!(!touches(77_002, VILLAGER));
    }
}
