//! Gensokyo Flight: in Gensokyo, Caps Lock takes you into the air. Your heart's PE and your food pay for
//! it, your Lunatic character sets how fast you fly and what your heart is like, and Shift is focus.
//! Characters' perks and abilities (Tewi's luck, Eirin's heal and the rest) are Lunatic's own now.

mod ban;
mod boost;
mod spare;
mod wolf;
pub mod spells;
pub mod characters;
mod heart;
mod motion;
mod roster;

use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, LazyLock, Mutex};

use mod_api::{
    AttachmentCodec, AttachmentError, AttachmentType, AttributeModifier, AttributeOperation,
    ClientHost, Compound, Flow, GameMode, Holder, LevelRandomHost, ModifierLifetime, PayloadBytes,
    PayloadId, PlayerRef, Registrar, RegistrationContext, ServerHost, ServerTickEvent,
    ServerTickPhase, Tag, Text,
};

use heart::Heart;
use roster::{Kind, Perk, Special, Stats};

/// The Gensokyo Portal's dimension.
pub const GENSOKYO: &str = "gensokyo_portal:gensokyo";
/// PE a second, flying; hovering, half.
pub const FLY_PE: f32 = 2.0;
/// Food exhaustion a second, flying (four a food point): the food goes with the PE.
const FLY_FOOD: f32 = 4.0;
/// Focus: danmaku and spell cards, melee, and armour.
const FOCUS_SHOT: f32 = 1.5;
const FOCUS_MELEE: f32 = 2.0;
const FOCUS_ARMOR: f64 = 0.5;
/// Focus: the hitbox, toward its middle.
const FOCUS_SIZE: f32 = 0.6;
const ARMOR: &str = "minecraft:armor";
const ARMOR_ID: &str = "gensokyo_flight_native:focus_armor";

/// Tags on each player for other mods to read: their heart's special (Touhou Items reads Range).
pub const SPECIAL_TAG: &str = "gensokyo_flight.special.";
pub const RANGE_TAG: &str = "gensokyo_flight.special.range";
/// On each player whose heart is awake (it has been full once and fills by itself): Lunatic
/// strengthens their character's perks and abilities.
pub const AWAKE_TAG: &str = "gensokyo_flight.heart_awake";
/// On each player flying under their heart now: Kappa Tech and Alice Dolls make the FE and
/// Puppeteer specials half again as strong.
pub const HEART_ON_TAG: &str = "gensokyo_flight.heart_on";
/// On a rabbit who turned her charged leap off (Lunatic's Charged Leap spell).
const LEAP_OFF_TAG: &str = "gensokyo_flight.leap_off";

impl Special {
    /// Whether the special works with the heart off too: Nitori's FE and Alice's Puppeteer. The
    /// rest work only in heart flight.
    pub(crate) fn always(self) -> bool {
        matches!(self, Special::Fe | Special::Puppeteer)
    }
}

const STATE: &str = "gensokyo_flight_native:state";
const KEYS: &str = "gensokyo_flight_native:keys";

#[derive(Default)]
struct Mod;

#[derive(Clone, Copy, Default)]
struct Flier {
    on: bool,
    focus: bool,
    heart: Heart,
    last: Option<[f64; 3]>,
    armor: f64,
    sent: u64,
}

#[derive(Default)]
struct Server {
    fliers: HashMap<u128, Flier>,
    /// Flying for free, by command.
    free: HashSet<u128>,
    /// Allowed to fly in the overworld too, by command.
    overworld: HashSet<u128>,
}

pub const OVERWORLD: &str = "minecraft:overworld";

fn flies_in(dimension: &str, overworld: bool) -> bool {
    dimension == GENSOKYO || (overworld && dimension == OVERWORLD)
}

static SERVER: LazyLock<Mutex<Server>> = LazyLock::new(Default::default);
/// Entity ids: players in Gensokyo (no fall damage), and those in focus with their special.
static GROUNDLESS: LazyLock<Mutex<HashSet<i32>>> = LazyLock::new(Default::default);
static FOCUSED: LazyLock<Mutex<HashSet<i32>>> = LazyLock::new(Default::default);
static SPECIALS: LazyLock<Mutex<HashMap<i32, Special>>> = LazyLock::new(Default::default);
static TICKS: AtomicU64 = AtomicU64::new(0);
/// Entity ids: how much harder each player's danmaku strikes, from their heart.
static HEARTFELT: LazyLock<Mutex<HashMap<i32, f32>>> = LazyLock::new(Default::default);
/// Lunatic's character weapons and Reisen's gun: each hit with one held spends a little PE for a
/// little more damage, in heart flight or out, until the heart runs dry and has to refill.
const PE_ITEMS: [&str; 5] = ["lunatic:yuuka_parasol", "lunatic:lampad_torch", "lunatic:hauchiwa_fan", "thkaguyamod:reisen_gun", "lunatic:patchouli_grimoire"];
const PE_ITEM_BONUS: f32 = 0.05;
const PE_ITEM_COST: f32 = 0.5;
/// Entity ids holding one with PE to give, and their hits since the last tick.
static PE_ARMED: LazyLock<Mutex<HashSet<i32>>> = LazyLock::new(Default::default);
static PE_HITS: LazyLock<Mutex<Vec<i32>>> = LazyLock::new(Default::default);
/// Damage charging for those weapons: ticks the use key has been held down since the last hit, up
/// to [`CHARGE_TICKS`], for up to [`CHARGE_BONUS`] more damage, while the heart is working. Let go,
/// the charge stays until the next hit; it builds only while held, as the doll's off-hand fire.
const CHARGE_TICKS: u32 = 40;
const CHARGE_BONUS: f32 = 0.5;
/// A held use key repeats its click every few ticks: a gap longer than this is a let-go.
const HOLD_GAP: u64 = 6;
/// Per player: the tick of their last use click with one of those weapons.
static USE_CLICKS: LazyLock<Mutex<HashMap<u128, u64>>> = LazyLock::new(Default::default);
/// Momiji's Wolf Shield (Lunatic's spell asks for it with [`SHIELD_ASK_TAG`]): for
/// [`SHIELD_TICKS`] it blocks all harm, for half her heart's PE and some saturation; while it is
/// up each hit she lands costs [`SHIELD_HIT_SHARE`] of her heart, and with nothing to pay she
/// can't strike.
const SHIELD_ASK_TAG: &str = "gensokyo_flight.wolf_shield";
/// On a player whose heart can pay a spell shot's PE now (Touhou Items reads it for Seiga's
/// danmaku); a shot that used it asks for the PE with [`PE_SPEND_TAG`].
const PE_READY_TAG: &str = "gensokyo_flight.pe_ready";
const PE_SPEND_TAG: &str = "gensokyo_flight.pe_spend";
/// Whole PE in the heart now, as `gensokyo_flight.pe_level.<n>`, and a price in tenths of PE to take
/// as `gensokyo_flight.pe_cost.<tenths>` (Patchouli's Grimoire's cards).
const PE_LEVEL_TAG: &str = "gensokyo_flight.pe_level.";
const PE_COST_TAG: &str = "gensokyo_flight.pe_cost.";
const SHIELD_TICKS: u64 = 600;
const SHIELD_SHARE: f32 = 0.5;
const SHIELD_HIT_SHARE: f32 = 0.05;
/// Exhaustion as the shield rises: two food points (saturation first).
const SHIELD_EXHAUSTION: f32 = 8.0;
/// Entity ids under the shield, and until which tick.
static SHIELDED: LazyLock<Mutex<HashMap<i32, u64>>> = LazyLock::new(Default::default);
/// Of those, the ones whose heart can pay for a strike now.
static SHIELD_STRIKE: LazyLock<Mutex<HashSet<i32>>> = LazyLock::new(Default::default);
/// Shielded players raising their Wolf Shield this tick: only then does it block.
static RAISED: LazyLock<Mutex<HashSet<i32>>> = LazyLock::new(Default::default);
static SHIELD_HITS: LazyLock<Mutex<Vec<i32>>> = LazyLock::new(Default::default);

fn never_blocked(damage_type: &str) -> bool {
    matches!(damage_type, "minecraft:out_of_world" | "minecraft:generic_kill")
}

static CHARGES: LazyLock<Mutex<HashMap<i32, u32>>> = LazyLock::new(Default::default);
static CHARGED: LazyLock<Mutex<HashMap<i32, f32>>> = LazyLock::new(Default::default);

fn charge_share(ticks: u32) -> f32 {
    CHARGE_BONUS * ticks.min(CHARGE_TICKS) as f32 / CHARGE_TICKS as f32
}

fn holds_pe_item(host: &dyn ServerHost, entity: mod_api::EntityRef) -> bool {
    let Some(living) = host.living(entity) else { return false };
    [mod_api::EquipmentSlot::MainHand, mod_api::EquipmentSlot::OffHand].into_iter().any(|slot| {
        living
            .equipment(host, slot)
            .is_some_and(|s| PE_ITEMS.contains(&s.item().id(host).as_str()))
    })
}
const LEAP_MIN: u8 = 4;
const LEAP_MAX: u8 = 20;
const LEAP_BASE: f32 = 0.45;
const LEAP_PER: f32 = 0.0175;

/// Each player's heart, kept with them: its PE (below 0 in debt) and whether it has woken.
static KEPT: AttachmentType<(f32, bool)> = AttachmentType {
    namespace: "gensokyo_flight_native",
    name: "heart",
    default: || (0.0, false),
    codec: Some(AttachmentCodec {
        encode: encode_heart,
        decode: decode_heart,
    }),
    copy_on_death: true,
    sync: false,
};

fn encode_heart(h: &(f32, bool)) -> Result<Compound, AttachmentError> {
    Ok([
        ("pe".into(), Tag::Float(h.0.to_bits())),
        ("awake".into(), Tag::Byte(i8::from(h.1))),
    ]
    .into())
}

fn decode_heart(data: &Compound) -> Result<(f32, bool), AttachmentError> {
    match (data.get(&"pe".into()), data.get(&"awake".into())) {
        (Some(Tag::Float(pe)), Some(Tag::Byte(awake))) => Ok((f32::from_bits(*pe), *awake != 0)),
        _ => Err(AttachmentError::Decode),
    }
}

/// The heart's PE and its most, each second, for Kappa Tech's heart item to show.
static SHOWN: AttachmentType<(i32, i32)> = AttachmentType {
    namespace: "gensokyo_flight_native",
    name: "heart_shown",
    default: || (0, 0),
    codec: Some(AttachmentCodec { encode: encode_shown, decode: decode_shown }),
    copy_on_death: true,
    sync: false,
};

fn encode_shown(s: &(i32, i32)) -> Result<Compound, AttachmentError> {
    Ok([("pe".into(), Tag::Int(s.0)), ("max".into(), Tag::Int(s.1))].into())
}

fn decode_shown(data: &Compound) -> Result<(i32, i32), AttachmentError> {
    match (data.get(&"pe".into()), data.get(&"max".into())) {
        (Some(Tag::Int(pe)), Some(Tag::Int(max))) => Ok((*pe, *max)),
        _ => Err(AttachmentError::Decode),
    }
}

/// PE Apples eaten (Kappa Tech counts them here): taken into the heart.
static APPLES: AttachmentType<i32> = AttachmentType {
    namespace: "kappa_tech",
    name: "pe_apple",
    default: || 0,
    codec: Some(AttachmentCodec {
        encode: encode_apples,
        decode: decode_apples,
    }),
    copy_on_death: true,
    sync: false,
};

fn encode_apples(n: &i32) -> Result<Compound, AttachmentError> {
    Ok([("apples".into(), Tag::Int(*n))].into())
}

fn decode_apples(data: &Compound) -> Result<i32, AttachmentError> {
    match data.get(&"apples".into()) {
        Some(Tag::Int(n)) => Ok(*n),
        _ => Err(AttachmentError::Decode),
    }
}

/// PE given by Kappa Tech's command, taken into the heart.
static GIFTS: AttachmentType<i32> = AttachmentType {
    namespace: "kappa_tech",
    name: "pe_gift",
    default: || 0,
    codec: Some(AttachmentCodec { encode: encode_toll, decode: decode_toll }),
    copy_on_death: true,
    sync: false,
};

/// PE the Doll Charger took from hearts (Kappa Tech puts it in the charger).
static TOLLS: AttachmentType<i32> = AttachmentType {
    namespace: "kappa_tech",
    name: "charger_toll",
    default: || 0,
    codec: Some(AttachmentCodec { encode: encode_toll, decode: decode_toll }),
    copy_on_death: true,
    sync: false,
};

fn encode_toll(pe: &i32) -> Result<Compound, AttachmentError> {
    Ok([("pe".into(), Tag::Int(*pe))].into())
}

fn decode_toll(data: &Compound) -> Result<i32, AttachmentError> {
    match data.get(&"pe".into()) {
        Some(Tag::Int(n)) => Ok(*n),
        _ => Err(AttachmentError::Decode),
    }
}

/// The PE one PE Apple gives a heart: 3 for the smallest (12 PE), in step with its size.
fn apple_pe(stats: &Stats) -> f32 {
    3.0 * stats.max / 12.0
}

const DOLL_CHARGER: &str = "kappa_tech:doll_charger";

/// Whether the player at `at` stands on (or in) a Doll Charger.
fn on_charger(host: &dyn ServerHost, p: PlayerRef, at: Option<[f64; 3]>) -> bool {
    let (Some(at), Some(level)) = (at, p.level(host)) else {
        return false;
    };
    [0.0, 0.2].iter().any(|d| {
        let pos = [
            at[0].floor() as i32,
            (at[1] - d).floor() as i32,
            at[2].floor() as i32,
        ];
        level.block(host, pos).map(|b| b.id(host)).as_deref() == Some(DOLL_CHARGER)
    })
}

fn stats_of(player: u128) -> Stats {
    roster::stats(characters::of(player).as_deref())
}

/// A Lunatic form a player is in, as its effects show it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Form {
    #[default]
    None,
    Bat,
    Tiny,
    Giant,
}

impl Form {
    /// Bats and small forms fly twice as fast.
    pub(crate) fn speed(self) -> f32 {
        if matches!(self, Form::Bat | Form::Tiny) { 2.0 } else { 1.0 }
    }
}

const BAT_EFFECT: &str = "lunatic:bat_transformation";
const TINY_EFFECTS: [&str; 1] = ["lunatic:tiny"];
const GIANT_EFFECTS: [&str; 2] = ["lunatic:giant", "lunatic:growing"];

fn form_of(host: &dyn ServerHost, p: PlayerRef) -> Form {
    let Some(effects) = host.living(p.entity()).and_then(|l| l.effects(host)) else { return Form::None };
    let ids: Vec<String> = effects.iter().map(|e| e.id.id(host)).collect();
    if ids.iter().any(|i| GIANT_EFFECTS.contains(&i.as_str())) {
        Form::Giant
    } else if ids.iter().any(|i| i == BAT_EFFECT) {
        Form::Bat
    } else if ids.iter().any(|i| TINY_EFFECTS.contains(&i.as_str())) {
        Form::Tiny
    } else {
        Form::None
    }
}

/// Players flying under the heart's flight now, for the spells that can't be cast in the air.
pub(crate) fn flying_now(player: u128) -> bool {
    SERVER.lock().ok().is_some_and(|s| s.fliers.get(&player).is_some_and(|f| f.on))
}

fn is_creative(host: &dyn ServerHost, p: PlayerRef) -> bool {
    matches!(p.game_mode(host), Some(GameMode::Creative))
}

/// Into the air, or back down.
fn set_flying(host: &mut dyn ServerHost, p: PlayerRef, on: bool, stats: &Stats) {
    let Some(mut a) = p.abilities(host) else {
        return;
    };
    let creative = matches!(
        p.game_mode(host),
        Some(GameMode::Creative | GameMode::Spectator)
    );
    if on {
        a.may_fly = true;
        a.flying = true;
        a.fly_speed = motion::fly_speed(stats.speed);
    } else {
        a.may_fly = creative;
        a.flying = creative && a.flying;
        a.fly_speed = 0.05;
    }
    let _ = p.set_abilities(host, a);
}

fn set_armor(host: &mut dyn ServerHost, p: PlayerRef, f: &mut Flier) {
    let Some(living) = host.living(p.entity()) else {
        return;
    };
    let Some(id) = mod_api::Identifier::parse_namespaced(ARMOR_ID) else {
        return;
    };
    let _ = living.remove_attribute_modifier(host, ARMOR, &id);
    let base = living.attribute_value(host, ARMOR).unwrap_or(0.0);
    f.armor = if f.focus && f.on {
        base * FOCUS_ARMOR
    } else {
        0.0
    };
    if f.armor > 0.0 {
        let m = AttributeModifier::new(id, f.armor, AttributeOperation::AddValue);
        let _ = living.add_attribute_modifier(host, ARMOR, m, ModifierLifetime::Transient);
    }
}

fn server_tick(host: &mut dyn ServerHost, tick: u64) {
    let players = host.players().server_players();
    characters::online(players.iter().map(|p| p.uuid()).collect());
    let mut groundless = HashSet::new();
    let mut focused = HashSet::new();
    let mut specials = HashMap::new();
    let mut heartfelt = HashMap::new();
    let mut armed = HashSet::new();
    let mut strike = HashSet::new();
    let shield_hits: Vec<i32> = SHIELD_HITS.lock().map(|mut h| std::mem::take(&mut *h)).unwrap_or_default();
    let mut charged = HashMap::new();
    let mut charges = CHARGES.lock().map(|c| c.clone()).unwrap_or_default();
    let hits: Vec<i32> = PE_HITS.lock().map(|mut h| std::mem::take(&mut *h)).unwrap_or_default();
    let Ok(mut s) = SERVER.lock() else { return };
    let online: HashSet<u128> = players.iter().map(|p| p.uuid()).collect();
    s.fliers.retain(|k, _| online.contains(k));
    for p in players {
        let uuid = p.uuid();
        let entity = p.entity();
        let id = entity.id() as i32;
        let owed = spells::take_owed_food(uuid);
        if owed > 0.0
            && let Some(food) = p.food(host)
        {
            let (level, saturation) = spells::after_meal(food.level, food.saturation, owed);
            let _ = p.set_saturation(host, saturation);
            let _ = p.set_food_level(host, level);
        }
        let form = form_of(host, p);
        let mut stats = stats_of(uuid);
        stats.speed *= form.speed();
        let creative = is_creative(host, p);
        let endless = creative || s.free.contains(&uuid);
        let wide = s.overworld.contains(&uuid);
        let here = p.level(host).is_some_and(|l| flies_in(&l.dimension_id(), wide));
        let at = entity.position(host);
        let mut f = match s.fliers.get(&uuid) {
            Some(f) => *f,
            None => {
                let (pe, awake) = KEPT
                    .get_existing(host, Holder::Player(uuid))
                    .ok()
                    .flatten()
                    .unwrap_or((0.0, false));
                Flier {
                    heart: Heart::kept(pe, awake),
                    ..Flier::default()
                }
            }
        };
        // PE Apples and given PE go into the heart in every mode.
        if tick % 10 == 0 {
            let eaten = APPLES
                .get_existing(host, Holder::Player(uuid))
                .ok()
                .flatten()
                .unwrap_or(0);
            if eaten > 0 && APPLES.set(host, Holder::Player(uuid), 0).is_ok() {
                f.heart.gain(eaten as f32 * apple_pe(&stats), &stats);
            }
            let gift = GIFTS.get_existing(host, Holder::Player(uuid)).ok().flatten().unwrap_or(0);
            if gift > 0 && GIFTS.set(host, Holder::Player(uuid), 0).is_ok() {
                f.heart.gain(gift as f32, &stats);
            }
        }
        // Creative (or free): flight never runs out and needs no woken heart, and the heart itself
        // is left as survival keeps it.
        if !endless {
            f.heart.tick(0.05, &stats);
            if tick % 10 == 0 {
                if on_charger(host, p, at) && f.heart.pay_toll() {
                    let owed = TOLLS.get_existing(host, Holder::Player(uuid)).ok().flatten().unwrap_or(0);
                    let _ = TOLLS.set(host, Holder::Player(uuid), owed.saturating_add(heart::CHARGER_TOLL as i32));
                }
            }
        }
        if tick % 20 == 0 && !SHIELDED.lock().is_ok_and(|s| s.contains_key(&id)) {
            wolf::tidy(host, uuid);
        }
        if tick % 20 == 0 {
            let _ = KEPT.set(host, Holder::Player(uuid), (f.heart.pe, f.heart.awake));
            let _ = SHOWN.set(host, Holder::Player(uuid), (f.heart.shown().floor() as i32, stats.max.round() as i32));
            let full = f.heart.awake && f.heart.pe >= stats.max - 0.001;
            spare::second(host, uuid, full, stats.rate(), f.on && stats.special == Special::Vexp);
            spare::broom(host, p, f.on && stats.special == Special::Vexp);
        }
        let asked = entity.tags(host).unwrap_or_default().iter().any(|t| t == SHIELD_ASK_TAG);
        if asked {
            let _ = entity.remove_tag(host, SHIELD_ASK_TAG);
            let up = SHIELDED.lock().is_ok_and(|s| s.contains_key(&id));
            let cost = SHIELD_SHARE * stats.max;
            if up {
                let _ = p.action_bar(host, Text::literal("Your Wolf Shield is already up"));
            } else if endless || (f.heart.usable() && f.heart.pe >= cost) {
                if !endless {
                    f.heart.spend(cost, &stats);
                }
                SHIELDED.lock().ok().map(|mut s| s.insert(id, tick + SHIELD_TICKS));
                let _ = p.add_exhaustion(host, SHIELD_EXHAUSTION);
                wolf::raise(host, uuid);
                let _ = p.action_bar(host, Text::literal("Wolf Shield up: 30 seconds. Raise it to block"));
            } else {
                let _ = p.action_bar(host, Text::literal("The Wolf Shield needs half your heart's PE"));
            }
        }
        {
            let tags = entity.tags(host).unwrap_or_default();
            if tags.iter().any(|t| t == PE_SPEND_TAG) {
                let _ = entity.remove_tag(host, PE_SPEND_TAG);
                if !endless {
                    f.heart.spend(PE_ITEM_COST, &stats);
                }
            }
            for t in tags.iter().filter(|t| t.starts_with(PE_COST_TAG)) {
                let tenths: f32 = t[PE_COST_TAG.len()..].parse().unwrap_or(0.0);
                let _ = entity.remove_tag(host, t);
                if !endless {
                    f.heart.spend(tenths / 10.0, &stats);
                }
            }
            let level = if endless { 999 } else if f.heart.usable() { f.heart.pe.floor() as i32 } else { 0 };
            let shown = format!("{PE_LEVEL_TAG}{level}");
            if !tags.iter().any(|t| *t == shown) {
                for t in tags.iter().filter(|t| t.starts_with(PE_LEVEL_TAG)) {
                    let _ = entity.remove_tag(host, t);
                }
                let _ = entity.add_tag(host, &shown);
            }
            let ready = endless || (f.heart.usable() && f.heart.pe >= PE_ITEM_COST);
            if ready != tags.iter().any(|t| t == PE_READY_TAG) {
                let _ = if ready { entity.add_tag(host, PE_READY_TAG) } else { entity.remove_tag(host, PE_READY_TAG) };
            }
        }
        let shield_until = SHIELDED.lock().ok().and_then(|s| s.get(&id).copied());
        if let Some(until) = shield_until {
            if tick >= until || host.living(entity).and_then(|l| l.health(host)).is_some_and(|h| h <= 0.0) {
                SHIELDED.lock().ok().map(|mut s| s.remove(&id));
                RAISED.lock().ok().map(|mut s| s.remove(&id));
                wolf::lower(host, uuid);
                let _ = p.action_bar(host, Text::literal("Wolf Shield down"));
            } else {
                let raised = host.living(entity).and_then(|l| l.is_blocking(host)) == Some(true);
                RAISED.lock().ok().map(|mut s| if raised { s.insert(id) } else { s.remove(&id) });
                let strikes = shield_hits.iter().filter(|h| **h == id).count();
                let per = SHIELD_HIT_SHARE * stats.max;
                if strikes > 0 && !endless {
                    f.heart.spend(per * strikes as f32, &stats);
                }
                if endless || (f.heart.usable() && f.heart.pe >= per) {
                    strike.insert(id);
                }
            }
        }
        let holding = holds_pe_item(host, entity);
        if holding && (endless || f.heart.working()) {
            let clicked = USE_CLICKS.lock().ok().and_then(|u| u.get(&uuid).copied()).is_some_and(|t| tick.saturating_sub(t) <= HOLD_GAP);
            let using = host.living(entity).is_some_and(|l| {
                let slot = match l.used_item_hand(host) {
                    Some(mod_api::Hand::Main) => mod_api::EquipmentSlot::MainHand,
                    Some(mod_api::Hand::Off) => mod_api::EquipmentSlot::OffHand,
                    None => return false,
                };
                l.equipment(host, slot).is_some_and(|s| PE_ITEMS.contains(&s.item().id(host).as_str()))
            });
            let c = charges.entry(id).or_insert(0);
            *c = if hits.contains(&id) {
                0
            } else if clicked || using {
                (*c + 1).min(CHARGE_TICKS)
            } else {
                *c
            };
            charged.insert(id, charge_share(*c));
        } else {
            charges.remove(&id);
        }
        if f.heart.usable() && holding {
            let n = hits.iter().filter(|h| **h == id).count();
            if n > 0 && !endless {
                f.heart.spend(PE_ITEM_COST * n as f32, &stats);
            }
            if f.heart.usable() {
                armed.insert(id);
            }
        }
        if f.on && form == Form::Giant {
            f.on = false;
            f.focus = false;
            set_flying(host, p, false, &stats);
            set_armor(host, p, &mut f);
            let _ = p.action_bar(host, Text::literal("You can't fly while giant"));
        }
        if f.on && !here {
            f.on = false;
            f.focus = false;
            set_flying(host, p, false, &stats);
            set_armor(host, p, &mut f);
        }
        if f.on {
            let moved = match (f.last, at) {
                (Some(a), Some(b)) => (0..3).map(|i| (a[i] - b[i]).powi(2)).sum::<f64>() > 0.0025,
                _ => false,
            };
            let mut keep = true;
            if !endless {
                let pe = if moved { FLY_PE } else { FLY_PE / 2.0 } / 20.0;
                let food = p.food(host);
                if !f.heart.spend(pe, &stats)
                    || !f.heart.usable()
                    || food.as_ref().is_some_and(|f| f.level <= 0)
                {
                    keep = false;
                } else if let Some(food) = food {
                    let _ = p.set_exhaustion(host, food.exhaustion + FLY_FOOD / 20.0);
                }
            }
            if keep {
                // Double-tapping jump drops creative flight: not this.
                if p.abilities(host).is_some_and(|a| !a.flying || !a.may_fly || (a.fly_speed - motion::fly_speed(stats.speed)).abs() > 1.0e-4) {
                    set_flying(host, p, true, &stats);
                }
                if tick % 20 == 0 {
                    set_armor(host, p, &mut f);
                }
            } else {
                f.on = false;
                f.focus = false;
                set_flying(host, p, false, &stats);
                set_armor(host, p, &mut f);
                let _ = p.action_bar(host, Text::literal("Your heart is spent: you fall"));
            }
        }
        f.last = at;
        if here {
            groundless.insert(id);
        }
        if f.on && f.focus {
            focused.insert(id);
        }
        let working = if f.on || stats.special.always() { stats.special } else { Special::None };
        specials.insert(id, working);
        if f.on && (endless || f.heart.working()) {
            heartfelt.insert(id, spare::danmaku_share(if endless { stats.max } else { f.heart.pe }, stats.max, stats.special == Special::Danmaku));
        }
        let perk = Perk::of(characters::of(uuid).as_deref());
        if tick % 5 == 0 {
            tag_special(host, entity, working);
            let on_tagged = entity.tags(host).unwrap_or_default().iter().any(|t| t == HEART_ON_TAG);
            if f.on && !on_tagged {
                let _ = entity.add_tag(host, HEART_ON_TAG);
            } else if !f.on && on_tagged {
                let _ = entity.remove_tag(host, HEART_ON_TAG);
            }
        }
        if tick % 20 == 0 {
            let tagged = entity.tags(host).unwrap_or_default().iter().any(|t| t == AWAKE_TAG);
            if f.heart.awake && !tagged {
                let _ = entity.add_tag(host, AWAKE_TAG);
            } else if !f.heart.awake && tagged {
                let _ = entity.remove_tag(host, AWAKE_TAG);
            }
        }
        if tick % 2 == 0 {
            let state = encode(&ClientState {
                here,
                hidden: boost::granted(host, uuid),
                bat: form == Form::Bat,
                leap_off: entity.tags(host).unwrap_or_default().iter().any(|t| t == LEAP_OFF_TAG),
                flash: spells::flashing(uuid),
                on: f.on,
                focus: f.focus,
                endless,
                kind: stats.kind,
                special: stats.special,
                speed: stats.speed,
                locked: !endless && f.heart.locked > 0.0,
                pe: f.heart.shown(),
                max: stats.max,
                perk,
            });
            let _ = p.send_payload(host, &PayloadId(STATE.into()), PayloadBytes(state));
            f.sent = tick;
        }
        s.fliers.insert(uuid, f);
    }
    drop(s);
    if let Ok(mut g) = GROUNDLESS.lock() {
        *g = groundless;
    }
    if let Ok(mut g) = FOCUSED.lock() {
        *g = focused;
    }
    if let Ok(mut g) = SPECIALS.lock() {
        *g = specials;
    }
    if let Ok(mut g) = HEARTFELT.lock() {
        *g = heartfelt;
    }
    if let Ok(mut g) = PE_ARMED.lock() {
        *g = armed;
    }
    if let Ok(mut g) = CHARGED.lock() {
        *g = charged;
    }
    if let Ok(mut g) = SHIELD_STRIKE.lock() {
        *g = strike;
    }
    if let Ok(mut g) = CHARGES.lock() {
        *g = charges;
    }
}

/// The player's special as a tag, `gensokyo_flight.special.range` and the like; others' gone.
fn tag_special(host: &mut dyn ServerHost, entity: mod_api::EntityRef, special: Special) {
    let want = (special != Special::None)
        .then(|| format!("{SPECIAL_TAG}{}", special.name().to_lowercase()));
    let tags = entity.tags(host).unwrap_or_default();
    for t in tags
        .iter()
        .filter(|t| t.starts_with(SPECIAL_TAG) && Some(t.as_str()) != want.as_deref())
    {
        let _ = entity.remove_tag(host, t);
    }
    if let Some(w) = want
        && !tags.contains(&w)
    {
        let _ = entity.add_tag(host, &w);
    }
}

/// A blow struck by hand, not a shot or a card.
fn is_melee(damage_type: &str, direct: i32, causing: i32) -> bool {
    let t = damage_type.rsplit(':').next().unwrap_or(damage_type);
    direct == causing
        && matches!(
            t,
            "player_attack"
                | "mob_attack"
                | "mob_attack_no_aggro"
                | "sting"
                | "mace_smash"
                | "spear"
        )
}

/// From a client: Caps Lock pressed (toggle), and whether Shift is held.
fn keys(host: &mut dyn ServerHost, player: PlayerRef, toggle: bool, focus: bool) {
    let uuid = player.uuid();
    let form = form_of(host, player);
    let mut stats = stats_of(uuid);
    stats.speed *= form.speed();
    let creative = is_creative(host, player);
    let Ok(mut s) = SERVER.lock() else { return };
    let endless = creative || s.free.contains(&uuid);
    let wide = s.overworld.contains(&uuid);
    let here = player.level(host).is_some_and(|l| flies_in(&l.dimension_id(), wide));
    let mut f = s.fliers.get(&uuid).copied().unwrap_or_default();
    if toggle && here {
        if f.on {
            f.on = false;
            f.focus = false;
            set_flying(host, player, false, &stats);
        } else if form == Form::Giant {
            let _ = player.action_bar(host, Text::literal("You can't fly while giant"));
        } else if endless || f.heart.usable() {
            f.on = true;
            set_flying(host, player, true, &stats);
        } else {
            let _ = player.action_bar(host, Text::literal("Your heart is spent: wait for it"));
        }
    }
    let focus = focus && f.on;
    if focus != f.focus || toggle {
        f.focus = focus;
        set_armor(host, player, &mut f);
    }
    s.fliers.insert(uuid, f);
}

// ---- What a client knows ----

#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct ClientState {
    here: bool,
    /// Their heart is not shown: they are in another mod's form, with its own.
    hidden: bool,
    /// In Lunatic's bat form: W, A, S and D glide when not flying.
    bat: bool,
    /// A rabbit with her charged leap turned off.
    leap_off: bool,
    /// A spell just paid PE: the heart shows a moment wherever they are.
    flash: bool,
    on: bool,
    focus: bool,
    endless: bool,
    kind: Kind,
    special: Special,
    speed: f32,
    locked: bool,
    pe: f32,
    max: f32,
    perk: Perk,
}

impl Default for Kind {
    fn default() -> Self {
        Kind::Balanced
    }
}

impl Default for Special {
    fn default() -> Self {
        Special::None
    }
}

fn encode(s: &ClientState) -> Vec<u8> {
    let flags = u8::from(s.here)
        | u8::from(s.on) << 1
        | u8::from(s.focus) << 2
        | u8::from(s.endless) << 3
        | u8::from(s.locked) << 4
        | u8::from(s.hidden) << 5
        | u8::from(s.flash) << 6
        | u8::from(s.bat) << 7;
    let mut b = vec![
        flags,
        s.kind.code(),
        s.special.code(),
        (s.speed * 100.0).round() as u8,
    ];
    b.extend_from_slice(&s.pe.to_le_bytes());
    b.extend_from_slice(&s.max.to_le_bytes());
    b.push(s.perk.code() | if s.leap_off { 0x80 } else { 0 });
    b
}

fn decode(b: &[u8]) -> Option<ClientState> {
    if b.len() < 12 {
        return None;
    }
    let f = b[0];
    Some(ClientState {
        here: f & 1 != 0,
        on: f & 2 != 0,
        focus: f & 4 != 0,
        endless: f & 8 != 0,
        locked: f & 16 != 0,
        hidden: f & 32 != 0,
        flash: f & 64 != 0,
        bat: f & 128 != 0,
        kind: Kind::from_code(b[1]),
        special: Special::from_code(b[2]),
        speed: f32::from(b[3]) / 100.0,
        pe: f32::from_le_bytes(b[4..8].try_into().ok()?),
        max: f32::from_le_bytes(b[8..12].try_into().ok()?),
        perk: Perk::from_code(b.get(12).copied().unwrap_or(0) & 0x7f),
        leap_off: b.get(12).is_some_and(|p| p & 0x80 != 0),
    })
}

#[derive(Default)]
struct Client {
    state: ClientState,
    caps_was: bool,
    focus_sent: bool,
    /// Caps Lock pressed, and Shift pressed or let go: to send.
    toggle: bool,
    focus_changed: bool,
    /// The vertical speed this tick's flight wants, if forward or back is held.
    climb: Option<f32>,
    own: Option<i32>,
    /// A bat's glide this tick: look yaw and the keys held.
    glide: Option<(f32, i8, i8)>,
    /// Where the player stood at the end of the last tick, for their speed.
    last_at: Option<[f64; 3]>,
    /// A rabbit holding jump on the ground: ticks held, and the leap to make on letting go.
    charge: u8,
    holding: bool,
    leap: Option<f32>,
}

static CLIENT: LazyLock<Mutex<Client>> = LazyLock::new(Default::default);

fn movement_input(host: &dyn ClientHost, e: &mut mod_api::MovementInputEvent) {
    let Ok(mut c) = CLIENT.lock() else { return };
    if c.state.perk.rabbit() && !c.state.on && !c.state.leap_off {
        let grounded = boost::grounded(host);
        if e.jump && grounded && (e.sneak || c.holding) {
            c.charge = (c.charge + 1).min(LEAP_MAX);
            c.holding = true;
            e.jump = false;
        } else if !e.jump && c.holding {
            if c.charge >= LEAP_MIN {
                c.leap = Some(LEAP_BASE + LEAP_PER * f32::from(c.charge));
            } else {
                e.jump = true;
            }
            c.holding = false;
            c.charge = 0;
        } else if !grounded {
            c.holding = false;
            c.charge = 0;
        }
    }
    let way = |plus: bool, minus: bool| i8::from(plus) - i8::from(minus);
    let (forward_key, left_key) = (way(e.forward_key, e.backward_key), way(e.left_key, e.right_key));
    c.glide = None;
    if c.state.bat && !c.state.on && !boost::active() && (forward_key != 0 || left_key != 0)
        && let Some(me) = host.local_player()
    {
        let m = me.entity();
        let free = !boost::grounded(host)
            && !me.abilities(host).is_some_and(|a| a.flying)
            && !m.is_in_water(host).unwrap_or(false)
            && !m.is_passenger(host).unwrap_or(false);
        if free {
            let yaw = m.rotation(host).map_or(0.0, |r| r[0]);
            c.glide = Some((yaw, forward_key, left_key));
        }
    }
    let caps = host.is_key_down(boost::CAPS_LOCK);
    let pressed = caps && !c.caps_was;
    c.caps_was = caps;
    if !c.state.here {
        c.climb = None;
        return;
    }
    // In Gensokyo Caps Lock is flight; Ctrl sprints on the ground, as anywhere.
    if pressed {
        c.toggle = true;
    }
    if c.state.on {
        e.sprint = false;
    }
    if !c.state.on {
        c.climb = None;
        return;
    }
    let focus = e.sneak;
    e.sneak = false;
    let pitch = host
        .local_player()
        .and_then(|p| p.entity().rotation(host))
        .map_or(0.0, |r| r[1]);
    let forward = e.forward;
    let (f, s) = motion::steer(forward, e.strafe, pitch, focus);
    e.forward = f;
    e.strafe = s;
    c.climb = (forward.abs() > 1.0e-3).then(|| motion::climb(forward, pitch, focus, c.state.speed));
    if focus != c.focus_sent {
        c.focus_sent = focus;
        c.focus_changed = true;
    }
}

fn send_keys(host: &mut dyn ClientHost, toggle: bool, focus: bool) {
    let _ = host.send_payload_to_server(
        &PayloadId(KEYS.into()),
        PayloadBytes(vec![u8::from(toggle), u8::from(focus)]),
    );
}

fn client_tick(host: &mut dyn ClientHost) {
    let own = host.local_player().map(|p| p.entity().id() as i32);
    let leap = CLIENT.lock().ok().and_then(|mut c| c.leap.take());
    if let Some(v) = leap {
        let vy = host.local_player().and_then(|p| p.entity().velocity(host)).map_or(0.0, |v| v[1] as f32);
        host.push_player([0.0, v / 0.98 - vy, 0.0]);
    }
    let glided = {
        let Ok(mut c) = CLIENT.lock() else { return };
        let v = boost::local_velocity(host, &mut c.last_at);
        c.glide.take().map(|(yaw, f, l)| boost::glide(v, yaw, f, l))
    };
    if let Some(p) = glided {
        host.push_player(p.map(|x| x.clamp(-3.9, 3.9)));
    }
    let (toggle, changed, focus, climb, on) = {
        let Ok(mut c) = CLIENT.lock() else { return };
        c.own = own;
        (
            std::mem::take(&mut c.toggle),
            std::mem::take(&mut c.focus_changed),
            c.focus_sent,
            c.climb.take(),
            c.state.on,
        )
    };
    if toggle || changed {
        send_keys(host, toggle, focus);
    }
    if on && let Some(want) = climb {
        let vy = host
            .local_player()
            .and_then(|p| p.entity().velocity(host))
            .map_or(0.0, |v| v[1] as f32);
        host.push_player([0.0, motion::push_to(want, vy), 0.0]);
    }
}

fn receive(bytes: &[u8]) {
    if let (Some(state), Ok(mut c)) = (decode(bytes), CLIENT.lock()) {
        if !state.on {
            c.focus_sent = false;
        }
        c.state = state;
    }
}

/// The heart over the hotbar, in Gensokyo or flying: a pip a PE, and the PE it holds. Never its
/// kind or special.
const STAR_EMPTY: &str = "gensokyo_flight_native:gui/pe_star_container";
const STAR_FULL: &str = "gensokyo_flight_native:gui/pe_star_full";
const STAR_HALF: &str = "gensokyo_flight_native:gui/pe_star_half";
const STAR: f32 = 7.0;
const STAR_ROW: usize = 20;

/// The heart over the hotbar, as purple stars, one a PE: only where you can fly (Gensokyo, or the
/// Overworld when `/thflight free … overworld` allows it).
fn draw_hud(draw: &mut dyn mod_api::DrawContext) {
    let Some(s) = CLIENT.lock().ok().map(|c| c.state) else {
        return;
    };
    if !(s.here || s.flash) || s.hidden {
        return;
    }
    let [w, h] = draw.size();
    let left = (w / 2.0 - 91.0).round();
    let y = h - 59.0;
    let max = s.max.round().max(1.0) as usize;
    let pe = s.pe;
    let tint = s.locked.then_some(0xFFFF_6060);
    for k in 0..max {
        let px = left + (k % STAR_ROW) as f32 * (STAR + 2.0);
        let py = y - (k / STAR_ROW) as f32 * (STAR + 1.0);
        let at = [px, py, STAR, STAR];
        draw.sprite(STAR_EMPTY, [0.0, 0.0, STAR, STAR], at, None);
        let held = pe - k as f32;
        if held >= 0.75 {
            draw.sprite(STAR_FULL, [0.0, 0.0, STAR, STAR], at, tint);
        } else if held >= 0.25 {
            draw.sprite(STAR_HALF, [0.0, 0.0, STAR, STAR], at, tint);
        }
    }
    let rows = max.div_ceil(STAR_ROW) as f32;
    let pe_text = if s.endless {
        format!("∞  {:.0} / {:.0} PE", pe.floor(), s.max)
    } else {
        format!("{:.0} / {:.0} PE", pe.floor(), s.max)
    };
    let mode = match (s.on, s.focus) {
        _ if !s.here => "",
        (true, true) => " · FOCUS",
        (true, false) => " · FLYING",
        _ => " · Caps Lock: fly",
    };
    // Only the heart and what it holds: its kind and special stay hidden.
    let label = format!("Heart {pe_text}{mode}");
    draw.text(
        &label,
        [left, y - (STAR + 1.0) * (rows - 1.0) - 10.0],
        if s.locked { 0xFFFF_7070 } else { 0xFFE8_9CFF },
        true,
    );
}

// ---- The payloads ----

struct Packet(&'static str);

impl mod_api::IPayloadHandler for Packet {
    fn handle(
        &self,
        bytes: mod_api::PayloadBytes,
        context: &mut dyn mod_api::IPayloadContext,
    ) -> Result<(), mod_api::PayloadHandleError> {
        if self.0 == boost::SPENT {
            if let (Ok(player), Ok(host)) = (context.player(), context.server_host()) {
                boost::spent(host, player, &bytes.0);
            }
        } else if self.0 == boost::STATE {
            if context.client_host().is_ok() {
                boost::receive(&bytes.0);
            }
        } else if self.0 == KEYS {
            let toggle = bytes.0.first().is_some_and(|b| *b != 0);
            let focus = bytes.0.get(1).is_some_and(|b| *b != 0);
            if let Ok(player) = context.player() {
                if let Ok(host) = context.server_host() {
                    keys(host, player, toggle, focus);
                }
            }
        } else if context.client_host().is_ok() {
            receive(&bytes.0);
        }
        Ok(())
    }
}

#[mod_api::horizon_mod]
impl mod_api::Hooks for Mod {
    fn register(&self, r: &mut dyn Registrar, _: &RegistrationContext) {
        let mut handlers = r.payload_handlers();
        let payloads = handlers.registrar("1");
        payloads
            .optional()
            .play_to_client(PayloadId(STATE.into()), Some(Arc::new(Packet(STATE))));
        payloads
            .optional()
            .play_to_server(PayloadId(KEYS.into()), Arc::new(Packet(KEYS)));
        payloads
            .optional()
            .play_to_client(PayloadId(boost::STATE.into()), Some(Arc::new(Packet(boost::STATE))));
        payloads
            .optional()
            .play_to_server(PayloadId(boost::SPENT.into()), Arc::new(Packet(boost::SPENT)));
    }

    fn server_tick(&self, host: &mut dyn ServerHost, event: &mut ServerTickEvent<'_>) {
        if matches!(
            event.phase,
            ServerTickPhase::ServerTickEnd {
                world_running: true
            }
        ) {
            server_tick(host, TICKS.fetch_add(1, Ordering::Relaxed));
            boost::server_tick(host);
        }
    }

    fn mouse_button_pre(&self, host: &mut dyn ClientHost, event: &mut mod_api::MouseButtonPreEvent) -> mod_api::Flow {
        if boost::alt_click(host, event.button, event.pressed, event.modifiers) {
            return mod_api::Flow::Cancel;
        }
        mod_api::Flow::Continue
    }

    fn movement_input(&self, host: &dyn ClientHost, event: &mut mod_api::MovementInputEvent) {
        if boost::active() {
            boost::movement_input(host, event);
        } else {
            movement_input(host, event);
        }
    }

    fn client_tick_post(&self, host: &mut dyn ClientHost, _: &mut mod_api::ClientTickPostEvent) {
        if boost::active() {
            boost::client_tick(host);
        } else {
            client_tick(host);
        }
    }

    fn render_gui_post(&self, _: &dyn ClientHost, event: &mut mod_api::RenderGuiPostEvent<'_>) {
        draw_hud(&mut *event.draw);
    }

    /// No fall damage anywhere in Gensokyo.
    /// Nothing of Alice Dolls, Kappa Tech or Yukari Gaps is placed or used in Gensokyo.
    #[listener(priority = 1000)]
    fn right_click_item(&self, host: mod_api::HostSide<'_>, event: &mut mod_api::RightClickItemEvent<'_>) -> Flow {
        if let mod_api::HostSide::Server(h) = &host
            && PE_ITEMS.contains(&event.click.stack.item().id(*h).as_str())
            && let Ok(mut u) = USE_CLICKS.lock()
        {
            if u.len() > 256 {
                u.clear();
            }
            u.insert(event.click.player, TICKS.load(Ordering::Relaxed));
        }
        ban::right_click_item(host, event)
    }

    #[listener(priority = 1000)]
    fn right_click_block(&self, host: mod_api::HostSide<'_>, event: &mut mod_api::RightClickBlockEvent<'_>) -> Flow {
        ban::right_click_block(host, event)
    }

    #[listener(priority = 1000)]
    fn entity_place(&self, host: &mut dyn ServerHost, event: &mut mod_api::EntityPlaceEvent) -> Flow {
        ban::entity_place(host, event)
    }

    #[listener(priority = 1000)]
    fn entity_interact(&self, host: mod_api::HostSide<'_>, event: &mut mod_api::EntityInteractEvent<'_>) -> Option<mod_api::InteractionResult> {
        ban::entity_interact(host, event)
    }

    fn living_fall(
        &self,
        _: &dyn mod_api::LoopContext,
        event: &mut mod_api::LivingFallEvent<'_>,
    ) -> Flow {
        let id = event.entity as i32;
        let own = CLIENT
            .lock()
            .ok()
            .and_then(|c| (c.state.here).then_some(c.own).flatten());
        if GROUNDLESS.lock().is_ok_and(|g| g.contains(&id)) || own == Some(id) {
            return Flow::Cancel;
        }
        Flow::Continue
    }

    /// Focus shrinks the hitbox toward its middle.
    fn entity_size(&self, _: &dyn mod_api::Host, event: &mut mod_api::EntitySizeEvent<'_>) {
        let id = event.entity.id() as i32;
        let own = CLIENT
            .lock()
            .ok()
            .and_then(|c| (c.state.on && c.state.focus).then_some(c.own).flatten());
        if FOCUSED.lock().is_ok_and(|f| f.contains(&id)) || own == Some(id) {
            for v in event.size.iter_mut() {
                *v *= FOCUS_SIZE;
            }
        }
    }

    /// Focus: danmaku and spell cards half again as strong, melee twice. A Danmaku heart's shots
    /// a fifth stronger, always. No fall damage in Gensokyo.
    fn living_incoming_damage(
        &self,
        _: &mut dyn LevelRandomHost,
        event: &mut mod_api::LivingIncomingDamageEvent<'_>,
    ) -> Flow {
        if event.kind.ends_with(":fall")
            && GROUNDLESS.lock().is_ok_and(|g| g.contains(&event.entity))
        {
            return Flow::Cancel;
        }
        if SHIELDED.lock().is_ok_and(|s| s.contains_key(&event.entity))
            && RAISED.lock().is_ok_and(|s| s.contains(&event.entity))
            && !never_blocked(event.source.damage_type)
        {
            return Flow::Cancel;
        }
        let causing = event.source.causing;
        if causing != 0 && causing != event.entity && SHIELDED.lock().is_ok_and(|s| s.contains_key(&causing)) {
            if !SHIELD_STRIKE.lock().is_ok_and(|s| s.contains(&causing)) {
                return Flow::Cancel;
            }
            SHIELD_HITS.lock().ok().map(|mut h| if h.len() < 256 { h.push(causing) });
        }
        if causing == 0 || causing == event.entity {
            return Flow::Continue;
        }
        let melee = is_melee(event.source.damage_type, event.source.direct, causing);
        let focus = FOCUSED.lock().is_ok_and(|f| f.contains(&causing));
        let special = SPECIALS
            .lock()
            .ok()
            .and_then(|s| s.get(&causing).copied())
            .unwrap_or(Special::None);
        let mut k = 1.0;
        if focus {
            k *= if melee { FOCUS_MELEE } else { FOCUS_SHOT };
        }
        if !melee && special == Special::Danmaku {
            k *= 1.0 + Special::Danmaku.share();
        }
        if !melee && let Some(share) = HEARTFELT.lock().ok().and_then(|h| h.get(&causing).copied()) {
            k *= 1.0 + share;
        }
        let armed = PE_ARMED.lock().is_ok_and(|a| a.contains(&causing));
        if armed {
            k *= 1.0 + PE_ITEM_BONUS;
        }
        let charge = CHARGED.lock().ok().and_then(|mut c| c.insert(causing, 0.0)).unwrap_or(0.0);
        k *= 1.0 + charge;
        if armed || charge > 0.0 {
            PE_HITS.lock().ok().map(|mut h| if h.len() < 256 { h.push(causing) });
        }
        if k != 1.0 {
            let d = event.container.new_damage();
            event.container.set_new_damage(d * k);
        }
        Flow::Continue
    }

    fn register_commands(
        &self,
        _: &mut dyn ServerHost,
        event: &mut mod_api::RegisterCommandsEvent<'_>,
    ) {
        for line in [
            "thflight free <player:player> <free:boolean>",
            "thflight free <player:player> <free:boolean> gensokyo",
            "thflight free <player:player> <free:boolean> overworld",
        ] {
            event.commands.push(mod_api::Command::op(line, 2));
        }
    }

    fn run_mod_command(
        &self,
        host: &mut dyn ServerHost,
        event: &mut mod_api::RunModCommandEvent<'_>,
    ) -> Flow {
        let c = event.command;
        if c.literals.first().map(|l| l.trim_start_matches('/')) != Some("thflight") {
            return Flow::Continue;
        }
        let mut player = None;
        let mut free = None;
        for a in &c.arguments {
            match &a.value {
                mod_api::CommandArgumentValue::Player(p) => player = Some(*p),
                mod_api::CommandArgumentValue::Boolean(b) => free = Some(*b),
                _ => {}
            }
        }
        let (Some(p), Some(free)) = (player, free) else {
            return Flow::Continue;
        };
        let overworld = c.literals.iter().any(|l| l == "overworld");
        if let Ok(mut s) = SERVER.lock() {
            if free {
                s.free.insert(p.uuid());
                if overworld {
                    s.overworld.insert(p.uuid());
                } else {
                    s.overworld.remove(&p.uuid());
                }
            } else {
                s.free.remove(&p.uuid());
                s.overworld.remove(&p.uuid());
            }
        }
        let name = p.name(host).unwrap_or_default();
        let line = match (free, overworld) {
            (true, true) => format!("{name} flies free in Gensokyo and the Overworld"),
            (true, false) => format!("{name} flies free in Gensokyo"),
            (false, _) => format!("{name}'s flight costs again, in Gensokyo only"),
        };
        let _ = p.tell(host, Text::literal(&line));
        Flow::Cancel
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn weapon_charge_fills_over_two_seconds() {
        assert_eq!(charge_share(0), 0.0);
        assert_eq!(charge_share(20), 0.25);
        assert_eq!(charge_share(400), 0.5);
    }

    #[test]
    fn the_overworld_needs_the_command() {
        assert!(flies_in(GENSOKYO, false));
        assert!(!flies_in(OVERWORLD, false));
        assert!(flies_in(OVERWORLD, true));
        assert!(!flies_in("minecraft:the_nether", true));
    }

    #[test]
    fn the_state_crosses_whole() {
        let s = ClientState {
            here: true,
            hidden: false,
            bat: true,
            leap_off: true,
            flash: true,
            on: true,
            focus: false,
            endless: false,
            kind: Kind::Quick,
            special: Special::Redline,
            speed: 1.25,
            locked: true,
            pe: 12.5,
            max: 18.0,
            perk: Perk::Reisen,
        };
        assert_eq!(decode(&encode(&s)), Some(s));
        assert_eq!(decode(&[1, 2]), None);
    }

    #[test]
    fn an_apple_fills_a_quarter_of_any_heart() {
        let small = roster::stats(Some("lunatic:cirno"));
        assert_eq!(small.max, 13.0);
        assert_eq!(apple_pe(&small), 3.25);
        let big = roster::stats(Some("lunatic:patchouli_knowledge"));
        assert_eq!(apple_pe(&big), 15.0);
    }

    #[test]
    fn shots_and_cards_are_not_melee() {
        assert!(is_melee("minecraft:player_attack", 7, 7));
        assert!(!is_melee("minecraft:thrown", 0, 7), "Touhou Items' danmaku");
        assert!(
            !is_melee("minecraft:thrown", 7, 7),
            "even named by its thrower"
        );
        assert!(!is_melee("minecraft:arrow", 9, 7));
        assert_eq!(
            RANGE_TAG,
            format!("{SPECIAL_TAG}{}", Special::Range.name().to_lowercase())
        );
    }
}
