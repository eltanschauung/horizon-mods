//! Wriggle's bugs. A few always keep her company, of whatever sort lives where she is, and each sort
//! has its [`Job`]: bees and beetles go and sting what she hits hard, each with a venom of its own;
//! butterflies and fireflies make her danmaku stronger and cheaper while they are about her, the
//! rare ones changing it too; moths and grubs are the best at stopping a part of a hit. Lunatic's
//! Magic page asks for the two spells with their tags: [`GATHER_TAG`] calls more of them,
//! [`FIRE_TAG`] sends her butterflies, fireflies and cicadas as danmaku.
//!
//! Now and then a dragonfly comes. It catches mosquitoes, which make every hit of hers bleed, and
//! sometimes a fly, which she can fire: it feeds her where it lands. As soon as she could eat, a
//! dragonfly gives her a mosquito it caught, or, with none, a fly it has held for long. With no place left, each
//! keeps hold of one it caught, until her hunger bar is no longer full. The rare ones
//! last longer than the others of their job.
//!
//! One that has done all it can stays a little while: it does nothing for her any more, and makes
//! nothing stronger, but Night Bug Storm still sends it, as a plain shot.
//!
//! Those that scavenge give her something for each thing she kills. And in every job there is one so
//! rare that it may come anywhere, and is far better than the rest.
//!
//! And she glows in the dark, by herself and with those of hers that shine ([`crate::glow`]).
//!
//! No bug is an entity: [`crate::bugs`] draws them.

use std::collections::{HashMap, HashSet};
use std::sync::{LazyLock, Mutex};

use mod_api::{ActiveEffect, ServerHost, Text};

use crate::bugs::{self, Swarm};
use crate::items::sound;
use crate::sdk::{Caster, SpellHost};
use crate::seiga::{has_tag, hunger, pay_levels, spell_boost};
use crate::shot::{Shot, form, shot_full, special};
use crate::vec::{Rng, V3, angle, v3};

pub const GATHER_TAG: &str = "thkaguyamod.wriggle_gather";
pub const FIRE_TAG: &str = "thkaguyamod.wriggle_fire";
const HER_TAG: &str = "lunatic.character.Wriggle_Nightbug";
const ALL_TAG: &str = "lunatic.all_characters";
/// `/lunatic passive wriggle` turned her bugs off: none come by themselves.
const OFF_TAG: &str = "lunatic.passive_off.wriggle_nightbug";
/// Lent her passives, or one of her spells, by an operator's command.
const LENT_TAGS: [&str; 3] = ["lunatic.passive.wriggle_nightbug", "lunatic.lent_spell.gather_bugs", "lunatic.lent_spell.night_bug_storm"];

/// Those that come of themselves, how many there are at the most with what they catch until she has
/// called more, and how often one comes.
const COMPANY: usize = 3;
const UNCALLED: usize = 4;
const COMES: u64 = 8 * 20;
/// The most she can have about her, what a call brings, and how many more with her heart awake, for
/// so many PE each.
pub const MOST: usize = 24;
pub const CALLED: usize = 3;
const CALLED_AWAKE: usize = 3;
const CALLED_PE: usize = 1;

/// How often they weaken a hit, with a moth or grub among them and without, and the ticks until they
/// may again.
const GUARDS_STOP: f32 = 0.5;
const STOPS: f32 = 0.30;
const STOP_REST: u64 = 10;
/// A hit under this is left to the weakest that guard; harder, and the strongest goes.
const LIGHT: f32 = 6.0;
/// How hard they throw back who hit her, from how near, and how long that one is slowed.
const SHOVE: f64 = 0.9;
const SHOVES: f64 = 6.0;
const SLOWED: i32 = 2 * 20;
/// A hit of hers has to do more than this for them to join in: not a fist's.
pub const HARD: f32 = 3.0;
const STING_REST: u64 = 30;
/// Poison of a shot of hers, in ticks.
const POISON: i32 = 3 * 20;
const DIVE: u64 = 16;

/// Half a level, or one of VEXP first, and a food point.
const GATHER_TENTHS: u32 = 10;
const GATHER_LEVELS: f32 = 0.5;
const GATHER_HUNGER: i32 = 8;
const GATHER_REST: u64 = 45 * 20;
const FIRE_TENTHS: u32 = 5;
const FIRE_HUNGER: i32 = 4;
const FIRE_LEVELS: f32 = 0.25;
const FIRE_REST: u64 = 20 * 20;
const VOLLEY: usize = 8;
/// The most all of them together add to her danmaku, and take off its price.
const MOST_POWER: f32 = 0.4;
const MOST_CHEAPER: f32 = 0.4;
/// The most shots Emerald Peacocks add to a volley.
const MOST_EXTRA: usize = 8;

/// One in so many that come is a dragonfly, and the most she can have.
const DRAGONFLY_IN: u32 = 8;
const DRAGONFLIES: usize = 3;
/// One comes by itself only this long after the last that did, and first of all when her food is
/// under this as a bug is about to come.
const HUNTER_COMES: u64 = 6 * 60 * 20;
const HUNGRY: i32 = 15;
/// How often one catches something, one in how many of those is a fly, and the most kept at a time.
const CATCHES: u64 = 10 * 20;
const FLY_IN: u32 = 4;
const LARDER: usize = 6;
/// One catch in so many is a mosquito full of blood; a robber fly brings beetles this often.
const BLOOD_IN: u32 = 20;
const BEETLE_IN: u32 = 3;
/// With a full mosquito her hits heal her this much, at most this often; drunk, it heals her more.
const SIP: f32 = 1.0;
const SIPS: u64 = 20;
const DRAUGHT: f32 = 6.0;
/// Bleeding from a mosquito, and what a fly leaves, in ticks.
const BLEEDS: i32 = 3 * 20;
const HUNGERS: i32 = 10 * 20;
/// One in so many that come is the best of its job.
const BEST_IN: u32 = 40;
/// Those that scavenge, wherever she is, and how many of them come to one thing she killed.
const SCAVENGERS: [u8; 3] = [bugs::COCKROACH, bugs::LEAFCUTTER_ANT, bugs::ANT_QUEEN];
const AT_ONCE: usize = 3;
/// One that stings or scavenges and has had nothing to do for so long goes home, but for the best.
const IDLE: u64 = 10 * 60 * 20;
/// How long one that has done all it can stays.
const EMPTY_STAYS: u64 = 30 * 20;
/// In the place of one that has: no bug at all.
const EMPTY: u8 = u8::MAX;
/// Between two mouthfuls.
const FEEDS: u64 = 20;
/// How long a fly is held before she is fed it: they are better sent.
const FLY_HELD: u64 = 120 * 20;
const BEETLE_HELD: u64 = 60 * 20;
/// What a mosquito and a fly are worth to her: half a drumstick each, and twice this in saturation.
const MOSQUITO_MEAL: f32 = 1.0;
const FLY_MEAL: f32 = 3.0;
const BEETLE_MEAL: f32 = 2.0;

/// What a bug does for her.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Job {
    Sting,
    /// Strengthens her danmaku, and becomes it.
    Shoot,
    Guard,
    /// Catches the next, and feeds her with them.
    Hunt,
    /// Makes her hits bleed.
    Bleed,
    /// Gives her something of what she kills.
    Scavenge,
    /// Has done all it can.
    Done,
}

pub fn job(kind: u8) -> Job {
    use bugs::*;
    match kind {
        BEE | TROPICAL_BEE | ICY_BEE | SINISTER_BEE | END_BEE | FIRE_BEETLE | ICE_BEETLE | GROUND_BEETLE | TARANTULA_HAWK | NETHER_HAWK => Job::Sting,
        ATLAS_MOTH | BRIMSTONE_MOTH | GRUB | CATERPILLAR | LATTICED_HEATH | CAVE_CENTIPEDE | GAMMAROACH => Job::Guard,
        COCKROACH | LEAFCUTTER_ANT | ANT_QUEEN | GOLDEN_COCKROACH => Job::Scavenge,
        DRAGONFLY | ROBBER_FLY => Job::Hunt,
        MOSQUITO | BLOOD_MOSQUITO => Job::Bleed,
        EMPTY => Job::Done,
        _ => Job::Shoot,
    }
}

/// At home anywhere.
fn stays(kind: u8) -> bool {
    caught(kind) || super_rare(kind) || matches!(job(kind), Job::Hunt | Job::Scavenge)
}

/// What a dragonfly caught.
fn caught(kind: u8) -> bool {
    matches!(kind, bugs::MOSQUITO | bugs::FLY | bugs::GROUND_BEETLE | bugs::BLOOD_MOSQUITO)
}

/// Those that give light.
fn shining(kind: u8) -> bool {
    matches!(kind, bugs::FIREFLY | bugs::FIRE_BEETLE | bugs::NETHER_HAWK)
}

/// How long one that is of use to her is held before she is fed it.
fn held(kind: u8) -> Option<u64> {
    match kind {
        bugs::FLY => Some(FLY_HELD),
        bugs::GROUND_BEETLE => Some(BEETLE_HELD),
        _ => None,
    }
}

/// Comes a quarter as often as the others of its job.
fn rare(kind: u8) -> bool {
    use bugs::*;
    matches!(kind, SINISTER_BEE | FIRE_BEETLE | ICE_BEETLE | BLUE_MORPHO | POSTMAN | EMERALD_PEACOCK | GOZORA_AZURE | TARANTULA_HAWK | CAVE_CENTIPEDE | ANT_QUEEN | BLOOD_MOSQUITO)
}

/// The one of its job that hardly ever comes, wherever she is.
fn best(of: Job) -> Option<u8> {
    use bugs::*;
    match of {
        Job::Sting => Some(NETHER_HAWK),
        Job::Shoot => Some(BATESIA),
        Job::Guard => Some(GAMMAROACH),
        Job::Hunt => Some(ROBBER_FLY),
        Job::Scavenge => Some(GOLDEN_COCKROACH),
        Job::Bleed | Job::Done => None,
    }
}

fn super_rare(kind: u8) -> bool {
    best(job(kind)) == Some(kind)
}

/// How much it can do for her before it is gone: as it is, rare, or the best there is.
fn lasts(kind: u8) -> u8 {
    let [plain, rarely, most] = match job(kind) {
        Job::Sting => [8, 16, 32],
        Job::Shoot | Job::Guard => [1, 3, 6],
        Job::Hunt => [3, 3, 8],
        Job::Scavenge => [5, 10, 20],
        Job::Bleed => [1, 20, 20],
        Job::Done => [1; 3],
    };
    if super_rare(kind) { most } else if rare(kind) { rarely } else { plain }
}

/// What one that lasts `now` has done, taking over from one that had done `done` of `before`.
fn takes_over(done: u8, before: u8, now: u8) -> u8 {
    (u16::from(done) * u16::from(now) / u16::from(before.max(1))) as u8
}

/// The part of a hit one takes off, never all of it; those that sting take nothing.
fn stops(kind: u8) -> f32 {
    use bugs::*;
    match kind {
        GAMMAROACH => 0.75,
        CAVE_CENTIPEDE => 0.6,
        ATLAS_MOTH => 0.5,
        BRIMSTONE_MOTH => 0.45,
        GRUB | LATTICED_HEATH => 0.4,
        CATERPILLAR => 0.35,
        FLY => 0.0,
        _ if matches!(job(kind), Job::Sting | Job::Hunt | Job::Bleed | Job::Scavenge | Job::Done) => 0.0,
        _ => 0.15,
    }
}

/// What a sting leaves: an effect, its level above the first, and its ticks.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Venom {
    Effect(&'static str, u8, i32),
    Burns(i32),
    Freezes(i32),
    /// Thrown back from who it hit.
    Shoved(u32),
}

fn venom(kind: u8) -> &'static [Venom] {
    use Venom::*;
    use bugs::*;
    match kind {
        TROPICAL_BEE => &[Effect("minecraft:poison", 1, 3 * 20)],
        ICY_BEE => &[Effect("minecraft:poison", 0, 3 * 20), Effect("minecraft:slowness", 1, 3 * 20)],
        END_BEE => &[Effect("minecraft:poison", 1, 5 * 20)],
        SINISTER_BEE => &[Effect("minecraft:wither", 1, 4 * 20)],
        FIRE_BEETLE => &[Burns(5 * 20)],
        GROUND_BEETLE => &[Effect("minecraft:weakness", 1, 4 * 20)],
        TARANTULA_HAWK => &[Effect("minecraft:slowness", 3, 3 * 20), Effect("minecraft:weakness", 0, 5 * 20)],
        NETHER_HAWK => &[Effect("minecraft:slowness", 5, 3 * 20), Effect("minecraft:wither", 2, 5 * 20), Burns(6 * 20)],
        ICE_BEETLE => &[Freezes(4 * 20), Effect("minecraft:slowness", 2, 4 * 20)],
        _ => &[Effect("minecraft:poison", 0, 4 * 20)],
    }
}

/// What the one whose hit it stops gets for it.
fn bites(kind: u8) -> &'static [Venom] {
    use Venom::*;
    match kind {
        bugs::CAVE_CENTIPEDE => &[Effect("minecraft:poison", 1, 5 * 20)],
        bugs::GAMMAROACH => &[Effect("minecraft:poison", 2, 8 * 20), Effect("minecraft:weakness", 1, 8 * 20)],
        _ => &[],
    }
}

/// How much harder her danmaku hits for one of them, and how much cheaper it is.
fn boon(kind: u8) -> (f32, f32) {
    use bugs::*;
    match kind {
        FIREFLY | SPECKLED_WOOD => (0.02, 0.02),
        MONARCH | CITRUS_SWALLOW => (0.03, 0.01),
        CABBAGE_WHITE => (0.01, 0.03),
        BLUE_MORPHO | POSTMAN => (0.06, 0.02),
        EMERALD_PEACOCK => (0.04, 0.04),
        GOZORA_AZURE => (0.03, 0.06),
        GLASSWING => (0.01, 0.04),
        ZEBRA_SWALLOW => (0.04, 0.01),
        BATESIA => (0.12, 0.12),
        _ => (0.0, 0.0),
    }
}

/// One sent as danmaku: its damage, speed and special, and the shots beside it: how many, their form,
/// colour and damage.
struct Sent {
    damage: f32,
    speed: f64,
    special: i32,
    beside: (u32, u8, u8, f32),
}

fn sent(kind: u8) -> Sent {
    use crate::items::color;
    use bugs::*;
    let (damage, speed, special, beside) = match kind {
        FIREFLY => (4.0, 0.9, 0, (2, form::SMALL, color::YELLOW, 2.0)),
        FLY => (4.0, 1.1, 0, (2, form::TINY, color::GREEN, 1.5)),
        MONARCH => (5.0, 0.9, 0, (2, form::SMALL, color::ORANGE, 2.0)),
        CABBAGE_WHITE => (4.0, 1.0, 0, (3, form::TINY, color::WHITE, 1.5)),
        SPECKLED_WOOD => (4.0, 0.9, 0, (3, form::SMALL, color::ORANGE, 1.5)),
        CITRUS_SWALLOW => (5.0, 1.0, 0, (2, form::RICE, color::YELLOW, 2.0)),
        BLUE_MORPHO => (8.0, 1.0, 0, (3, form::CRYSTAL, color::BLUE, 3.0)),
        POSTMAN => (7.0, 0.9, special::IGNITE, (3, form::SCALE, color::RED, 2.5)),
        EMERALD_PEACOCK => (6.0, 0.9, 0, (5, form::RICE, color::GREEN, 2.0)),
        GLASSWING => (4.0, 1.2, 0, (3, form::CRYSTAL, color::WHITE, 1.5)),
        ZEBRA_SWALLOW => (5.0, 1.0, 0, (3, form::OVAL, color::WHITE, 2.0)),
        BATESIA => (12.0, 1.1, 0, (8, form::BUTTERFLY, color::YELLOW, 3.0)),
        GOZORA_AZURE => (6.0, 1.4, 0, (3, form::OVAL, color::AQUA, 2.5)),
        _ => (4.0, 0.9, 0, (2, form::SMALL, color::GREEN, 2.0)),
    };
    Sent { damage, speed, special, beside }
}

/// One that has done all it can, sent: a plain shot, with none beside it.
const EMPTY_SENT: Sent = Sent { damage: 4.0, speed: 0.9, special: 0, beside: (0, 0, 0, 0.0) };

struct Bugs {
    me: u32,
    dimension: String,
    kinds: Vec<u8>,
    natives: &'static [u8],
    next: u64,
    stop_at: u64,
    sting_at: u64,
    dives: Vec<(u8, u32, u64)>,
    /// Whether bugs come by themselves.
    comes: bool,
    /// Whether dragonflies live here, when they catch something next, and when one may feed her.
    hunts: bool,
    catch_at: u64,
    feed_at: u64,
    /// When a full mosquito heals her again.
    sip_at: u64,
    /// When each fly she has was caught, in the order of `kinds`.
    flies: Vec<u64>,
    /// What her dragonflies caught with no place left for it, and hold on to: one each, a robber fly
    /// two. It takes no place, and does nothing until she is fed it or a place is free.
    grip: Vec<u8>,
    /// How often each has stung or fed her, by its place in `kinds`; none said is never.
    done: Vec<u8>,
    /// Since when each has had nothing to do, or has done all it can; none, until it is next looked at.
    busy: Vec<u64>,
    /// When the next dragonfly may come by itself.
    hunter_at: u64,
}

struct State {
    now: u64,
    rng: Rng,
    by: HashMap<u128, Bugs>,
    hers: HashMap<u32, u128>,
    ready: HashMap<(u128, bool), u64>,
    /// Whom to sting, and with what.
    stings: Vec<(u32, Venom)>,
    /// Where bugs stopped a hit since the last tick.
    stopped: Vec<u128>,
    ours: HashSet<u32>,
    /// Flies in the air, and whose; and who is to be fed.
    flies: HashMap<u32, u128>,
    meals: Vec<(u128, f32)>,
    /// Health from mosquitoes full of blood.
    heals: Vec<(u128, f32)>,
}

impl State {
    fn new() -> State {
        State {
            now: 0,
            rng: Rng::new(0x3B06),
            by: HashMap::new(),
            hers: HashMap::new(),
            ready: HashMap::new(),
            stings: Vec::new(),
            stopped: Vec::new(),
            ours: HashSet::new(),
            flies: HashMap::new(),
            heals: Vec::new(), meals: Vec::new(),
        }
    }
}

static STATE: LazyLock<Mutex<State>> = LazyLock::new(|| Mutex::new(State::new()));
static TOLD: LazyLock<Mutex<HashMap<u128, Vec<u8>>>> = LazyLock::new(Default::default);

/// What lives in `biome`, by day or night: some of every job.
pub fn natives(dimension: &str, biome: &str, night: bool) -> &'static [u8] {
    use bugs::*;
    let b = biome.rsplit(':').next().unwrap_or(biome);
    let any = |of: &[&str]| of.iter().any(|w| b.contains(w));
    if dimension == "minecraft:the_end" {
        &[END_BEE, SINISTER_BEE, GOZORA_AZURE, FIREFLY, ATLAS_MOTH]
    } else if dimension == "minecraft:the_nether" {
        &[FIRE_BEETLE, SINISTER_BEE, POSTMAN, FIREFLY, ATLAS_MOTH, BRIMSTONE_MOTH, CAVE_CENTIPEDE]
    } else if any(&["lush_caves"]) {
        &[TROPICAL_BEE, FIREFLY, GLASSWING, EMERALD_PEACOCK, GRUB, CATERPILLAR, CAVE_CENTIPEDE]
    } else if any(&["deep_dark", "caves"]) {
        &[BEE, SINISTER_BEE, FIREFLY, GRUB, CAVE_CENTIPEDE]
    } else if any(&["swamp"]) {
        if night { &[BEE, SINISTER_BEE, FIREFLY, GRUB, CAVE_CENTIPEDE] } else { &[BEE, FIREFLY, ZEBRA_SWALLOW, EMERALD_PEACOCK, CICADA, GRUB, CAVE_CENTIPEDE] }
    } else if any(&["jungle"]) {
        if night { &[TROPICAL_BEE, SINISTER_BEE, TARANTULA_HAWK, FIREFLY, ATLAS_MOTH, CAVE_CENTIPEDE] } else { &[TROPICAL_BEE, TARANTULA_HAWK, GLASSWING, MONARCH, BLUE_MORPHO, POSTMAN, EMERALD_PEACOCK, CICADA, CATERPILLAR] }
    } else if any(&["desert", "badlands", "savanna"]) {
        if night { &[BEE, FIRE_BEETLE, TARANTULA_HAWK, FIREFLY, BRIMSTONE_MOTH, ATLAS_MOTH, CAVE_CENTIPEDE] } else { &[BEE, FIRE_BEETLE, TARANTULA_HAWK, MONARCH, CITRUS_SWALLOW, GRUB] }
    } else if any(&["snow", "frozen", "ice", "jagged", "grove"]) && !any(&["cherry"]) {
        &[ICY_BEE, ICE_BEETLE, CABBAGE_WHITE, GOZORA_AZURE, GRUB, ATLAS_MOTH]
    } else if any(&["ocean", "beach", "shore", "river", "stony", "windswept"]) {
        if night { &[BEE, SINISTER_BEE, FIREFLY, BRIMSTONE_MOTH] } else { &[BEE, CABBAGE_WHITE, GOZORA_AZURE, GRUB, LATTICED_HEATH] }
    } else if any(&["pale_garden"]) {
        &[BEE, SINISTER_BEE, SPECKLED_WOOD, ATLAS_MOTH, LATTICED_HEATH, CAVE_CENTIPEDE]
    } else if any(&["forest", "taiga"]) && !any(&["flower"]) {
        if night { &[BEE, SINISTER_BEE, FIREFLY, BRIMSTONE_MOTH, LATTICED_HEATH, CAVE_CENTIPEDE] } else { &[BEE, SPECKLED_WOOD, GLASSWING, CITRUS_SWALLOW, CICADA, EMERALD_PEACOCK, CATERPILLAR] }
    } else if night {
        &[BEE, SINISTER_BEE, FIREFLY, BRIMSTONE_MOTH, LATTICED_HEATH, CAVE_CENTIPEDE]
    } else {
        // Plains, meadows, flower forests, cherry groves, and what no list knows.
        &[BEE, MONARCH, CABBAGE_WHITE, ZEBRA_SWALLOW, BLUE_MORPHO, CATERPILLAR, LATTICED_HEATH]
    }
}

/// Whether dragonflies live in `biome`: most of the overworld that is neither cold, dry nor dark.
fn dragonflies(dimension: &str, biome: &str) -> bool {
    let b = biome.rsplit(':').next().unwrap_or(biome);
    let not = ["snow", "frozen", "ice", "jagged", "desert", "badlands", "deep_dark", "dripstone"];
    !matches!(dimension, "minecraft:the_nether" | "minecraft:the_end") && !not.iter().any(|w| b.contains(w))
}

/// One of `from` with the job `of`, the rare ones less often, and now and then the best there is.
fn pick(rng: &mut Rng, from: &[u8], of: Job) -> u8 {
    if let Some(kind) = best(of)
        && rng.int(BEST_IN) == 0
    {
        return kind;
    }
    let from = if of == Job::Scavenge { &SCAVENGERS } else { from };
    let weight = |k: u8| if rare(k) { 1 } else { 4 };
    let fit = || from.iter().copied().filter(|k| job(*k) == of);
    let mut left = rng.int(fit().map(weight).sum::<u32>().max(1));
    for k in fit() {
        if left < weight(k) {
            return k;
        }
        left -= weight(k);
    }
    from.first().copied().unwrap_or(bugs::FIREFLY)
}

/// The next to come: of the job she has the fewest for.
fn next(rng: &mut Rng, have: &[u8], from: &[u8]) -> u8 {
    let of = [Job::Shoot, Job::Sting, Job::Guard, Job::Scavenge].into_iter().min_by_key(|j| have.iter().filter(|k| job(**k) == *j).count());
    pick(rng, from, of.unwrap_or(Job::Shoot))
}

impl Bugs {
    /// Whether bug `i` has done all it can.
    fn empty(&self, i: usize) -> bool {
        self.done.get(i).is_some_and(|n| *n >= lasts(self.kinds[i]))
    }

    /// Her bugs, with [`EMPTY`] in the place of those that have done all they can.
    fn working(&self) -> Vec<u8> {
        self.kinds.iter().enumerate().map(|(i, k)| if self.empty(i) { EMPTY } else { *k }).collect()
    }

    /// How many still do something for her.
    fn many(&self) -> usize {
        (0..self.kinds.len()).filter(|i| !self.empty(*i)).count()
    }

    /// Makes a place, when all are taken, by one that has done all it can: whether there is one.
    fn place(&mut self) -> bool {
        if self.kinds.len() >= MOST && let Some(i) = (0..self.kinds.len()).find(|i| self.empty(*i)) {
            self.lose(i);
        }
        self.kinds.len() < MOST
    }

    /// Bug `i` stung or fed her once more: how often that is now.
    fn does(&mut self, i: usize) -> u8 {
        self.done.resize(self.kinds.len(), 0);
        self.done[i] = self.done[i].saturating_add(1);
        if let Some(t) = self.busy.get_mut(i) {
            *t = 0;
        }
        self.done[i]
    }

    /// Bug `i` stopped a hit, healed her or saw to a kill.
    fn spend(&mut self, i: usize) -> u8 {
        self.does(i);
        self.kinds[i]
    }

    /// Those a storm sends, and whether each had done all it could: her danmaku bugs, the newest
    /// first, then as many of those with nothing else left to do. They are gone, a rare one only
    /// after some times.
    fn storm(&mut self) -> Vec<(u8, bool)> {
        let jobs = self.working();
        let of = |want: Job| (0..jobs.len()).rev().filter(|i| job(jobs[*i]) == want).collect::<Vec<_>>();
        let mut who = [of(Job::Shoot), of(Job::Done)].concat();
        who.truncate(VOLLEY);
        who.sort_unstable_by(|a, b| b.cmp(a));
        who.into_iter()
            .map(|i| {
                let sent = (self.kinds[i], jobs[i] == EMPTY);
                if sent.1 || self.does(i) >= lasts(sent.0) {
                    self.lose(i);
                }
                sent
            })
            .collect()
    }

    /// Those that did all they could a while ago leave, and those left with nothing to do.
    fn retire(&mut self, now: u64) {
        self.dives.retain(|d| now < d.2);
        self.busy.resize(self.kinds.len(), 0);
        self.busy.iter_mut().filter(|t| **t == 0).for_each(|t| *t = now.max(1));
        for i in (0..self.kinds.len()).rev() {
            let spent = self.empty(i) && now >= self.busy[i] + EMPTY_STAYS;
            let idle = matches!(job(self.kinds[i]), Job::Sting | Job::Scavenge) && !super_rare(self.kinds[i]) && now >= self.busy[i] + IDLE;
            if (spent || idle) && !self.dives.iter().any(|d| usize::from(d.0) == i) {
                self.lose(i);
            }
        }
    }

    /// One more comes, now and then a dragonfly.
    fn come(&mut self, rng: &mut Rng) {
        let working = self.working();
        let have = working.iter().filter(|k| job(**k) == Job::Hunt).count();
        let bug = if self.hunts && have < DRAGONFLIES && rng.int(DRAGONFLY_IN) == 0 { pick(rng, &[bugs::DRAGONFLY], Job::Hunt) } else { next(rng, &working, self.natives) };
        self.kinds.push(bug);
    }

    /// One comes by itself. With no dragonfly about her and none come lately, it may be one, and it
    /// is when she is hungry.
    fn arrive(&mut self, now: u64, hungry: bool, rng: &mut Rng) {
        let working = self.working();
        let may = self.hunts && now >= self.hunter_at && !working.iter().any(|k| job(*k) == Job::Hunt);
        let bug = if may && (hungry || rng.int(DRAGONFLY_IN) == 0) {
            self.hunter_at = now + HUNTER_COMES;
            pick(rng, &[bugs::DRAGONFLY], Job::Hunt)
        } else {
            next(rng, &working, self.natives)
        };
        self.kinds.push(bug);
    }

    /// Her dragonflies catch something when it is time, each as often as the others.
    fn hunt(&mut self, now: u64, rng: &mut Rng) {
        // A robber fly hunts as two, and brings beetles, and more flies.
        let working = self.working();
        let robber = working.iter().filter(|k| **k == bugs::ROBBER_FLY).count() as u64;
        let hunters = robber + working.iter().filter(|k| job(**k) == Job::Hunt).count() as u64;
        self.grip.truncate(hunters as usize);
        // A place is free: one lets go of what it holds.
        if self.has_room() && !self.grip.is_empty() {
            let bug = self.grip.remove(0);
            self.keep(bug, now);
        }
        if hunters == 0 {
            self.catch_at = 0;
        } else if self.catch_at == 0 {
            self.catch_at = now + CATCHES / hunters;
        } else if now >= self.catch_at {
            self.catch_at = now + CATCHES / hunters;
            let room = self.has_room();
            if room || self.grip.len() < hunters as usize {
                let bug = if rng.int(BLOOD_IN) == 0 {
                    bugs::BLOOD_MOSQUITO
                } else if robber > 0 && rng.int(BEETLE_IN) == 0 {
                    bugs::GROUND_BEETLE
                } else if rng.int(if robber > 0 { 2 } else { FLY_IN }) == 0 {
                    bugs::FLY
                } else {
                    bugs::MOSQUITO
                };
                if room { self.keep(bug, now) } else { self.grip.push(bug) }
            }
        }
    }

    /// Whether there is a place for one more they catch.
    fn has_room(&self) -> bool {
        let working = self.working();
        let catches = working.iter().filter(|k| caught(**k)).count();
        let hunters = working.iter().filter(|k| job(**k) == Job::Hunt).count();
        let many = self.many();
        let most = if many - catches - hunters > COMPANY { MOST } else { UNCALLED };
        many < most && self.kinds.len() < MOST && catches < LARDER
    }

    /// What they caught takes its place about her.
    fn keep(&mut self, bug: u8, now: u64) {
        self.kinds.push(bug);
        if held(bug).is_some() {
            self.flies.push(now);
        }
    }

    /// Her hunger bar is no longer full: the first a dragonfly holds is given to her, but for the
    /// mosquitoes full of blood. What it is worth.
    fn hand(&mut self, now: u64) -> Option<f32> {
        if now < self.feed_at {
            return None;
        }
        let i = self.grip.iter().position(|k| *k != bugs::BLOOD_MOSQUITO)?;
        let meal = match self.grip.remove(i) {
            bugs::MOSQUITO => MOSQUITO_MEAL,
            bugs::GROUND_BEETLE => BEETLE_MEAL,
            _ => FLY_MEAL,
        };
        self.fed(now);
        Some(meal)
    }

    /// One of what they caught, given to her: a mosquito, or with none a fly held long enough. What it is
    /// worth.
    fn feed(&mut self, now: u64) -> Option<f32> {
        let working = self.working();
        if now < self.feed_at || !working.iter().any(|k| job(*k) == Job::Hunt) {
            return None;
        }
        let at = |kind| working.iter().position(|k| *k == kind);
        // Beetles before flies, and of each the one held longest.
        let kept = |kind| {
            let all = self.kinds.iter().enumerate().filter(|(_, k)| held(**k).is_some()).zip(&self.flies);
            all.filter(|((i, _), t)| working[*i] == kind && held(kind).is_some_and(|h| now >= **t + h)).map(|((i, _), _)| i).next()
        };
        let (i, meal) = at(bugs::MOSQUITO)
            .map(|i| (i, MOSQUITO_MEAL))
            .or_else(|| Some((kept(bugs::GROUND_BEETLE)?, BEETLE_MEAL)))
            .or_else(|| Some((kept(bugs::FLY)?, FLY_MEAL)))?;
        self.bring(i, now);
        Some(meal)
    }

    /// Badly hurt, she is brought a mosquito full of blood, if she has one.
    fn drink(&mut self, now: u64) -> bool {
        let working = self.working();
        if now < self.feed_at || !working.iter().any(|k| job(*k) == Job::Hunt) {
            return false;
        }
        if let Some(i) = self.grip.iter().position(|k| *k == bugs::BLOOD_MOSQUITO) {
            self.grip.remove(i);
            self.fed(now);
            return true;
        }
        let Some(i) = working.iter().position(|k| *k == bugs::BLOOD_MOSQUITO) else { return false };
        self.bring(i, now);
        true
    }

    /// A dragonfly brings her bug `i`.
    fn bring(&mut self, i: usize, now: u64) {
        self.lose(i);
        self.fed(now);
    }

    /// A dragonfly has fed her: it catches nothing more once it has done so often enough.
    fn fed(&mut self, now: u64) {
        self.feed_at = now + FEEDS;
        // The one that has fed her most does it, so they do not all leave at once.
        let working = self.working();
        let most = (0..working.len()).filter(|i| job(working[*i]) == Job::Hunt).max_by_key(|i| self.done.get(*i).copied().unwrap_or(0));
        if let Some(i) = most {
            self.does(i);
        }
    }

    /// Bug `i` is gone; those off stinging keep their places.
    fn lose(&mut self, i: usize) -> u8 {
        self.dives.retain(|d| usize::from(d.0) != i);
        for d in &mut self.dives {
            d.0 -= u8::from(usize::from(d.0) > i);
        }
        if i < self.done.len() {
            self.done.remove(i);
        }
        if i < self.busy.len() {
            self.busy.remove(i);
        }
        if held(self.kinds[i]).is_some() {
            let before = self.kinds[..i].iter().filter(|k| held(**k).is_some()).count();
            if before < self.flies.len() {
                self.flies.remove(before);
            }
        }
        self.kinds.remove(i)
    }
}

/// Which one takes the hit, and what is left of it: one that guards before one that shoots, and the
/// strongest of them, or the weakest for a light hit.
pub fn stop(amount: f32, kinds: &[u8]) -> (Option<usize>, f32) {
    let guards = kinds.iter().any(|k| job(*k) == Job::Guard);
    let all = (0..kinds.len()).filter(|i| stops(kinds[*i]) > 0.0 && (!guards || job(kinds[*i]) == Job::Guard));
    let by = |a: &usize, b: &usize| stops(kinds[*a]).total_cmp(&stops(kinds[*b]));
    let one = if amount < LIGHT { all.min_by(by) } else { all.max_by(by) };
    (one, one.map_or(amount, |i| amount * (1.0 - stops(kinds[i]))))
}

/// A hit of `amount` on `victim`: what is left of it once her bugs have had a say.
pub fn guarded(victim: u32, causing: i32, kind: &str, amount: f32) -> f32 {
    if causing <= 0 || causing as u32 == victim || amount <= 0.0 || matches!(kind, "minecraft:generic_kill" | "minecraft:out_of_world") {
        return amount;
    }
    let Ok(mut s) = STATE.lock() else { return amount };
    let s = &mut *s;
    let Some(uuid) = s.hers.get(&victim).copied() else { return amount };
    let Some(b) = s.by.get_mut(&uuid) else { return amount };
    let working = b.working();
    if s.now < b.stop_at || working.iter().all(|k| stops(*k) <= 0.0) {
        return amount;
    }
    b.stop_at = s.now + STOP_REST;
    let often = if working.iter().any(|k| job(*k) == Job::Guard) { GUARDS_STOP } else { STOPS };
    if s.rng.float() >= often {
        return amount;
    }
    let (Some(i), left) = stop(amount, &working) else { return amount };
    let kind = b.spend(i);
    let mut bitten: Vec<(u32, Venom)> = bites(kind).iter().map(|v| (causing as u32, *v)).collect();
    if job(kind) == Job::Guard {
        bitten.push((causing as u32, Venom::Shoved(victim)));
        bitten.push((causing as u32, Venom::Effect("minecraft:slowness", 1, SLOWED)));
    }
    b.next = b.next.max(s.now + COMES);
    s.stings.extend(bitten);
    s.stopped.push(uuid);
    left
}

/// What the butterflies and fireflies about `me` make of her danmaku.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Boons {
    power: f32,
    cheaper: f32,
    /// Blue Morphos turn some of its small shots into butterflies, Postmen set some alight, Gozora
    /// Azures speed it up, and each Emerald Peacock adds two shots to a volley.
    butterflies: bool,
    burns: bool,
    quick: bool,
    extra: usize,
    /// A Batesia makes every fourth shot do twice as much.
    doubles: bool,
}

fn boons_of(kinds: &[u8]) -> Boons {
    let (power, cheaper) = kinds.iter().map(|k| boon(*k)).fold((0.0, 0.0), |a, b| (a.0 + b.0, a.1 + b.1));
    Boons {
        power: 1.0 + power.min(MOST_POWER),
        cheaper: 1.0 - cheaper.min(MOST_CHEAPER),
        butterflies: kinds.contains(&bugs::BLUE_MORPHO),
        burns: kinds.contains(&bugs::POSTMAN),
        quick: kinds.contains(&bugs::GOZORA_AZURE),
        extra: (2 * kinds.iter().filter(|k| **k == bugs::EMERALD_PEACOCK).count()).min(MOST_EXTRA),
        doubles: kinds.contains(&bugs::BATESIA),
    }
}

fn boons(me: u32) -> Option<Boons> {
    let s = STATE.lock().ok()?;
    s.by.get(s.hers.get(&me)?).map(|b| boons_of(&b.working()))
}

/// How many times as hard the danmaku of `me` hits, and what is left of its price, for her bugs.
pub fn power(me: u32) -> f32 {
    boons(me).map_or(1.0, |b| b.power)
}

pub fn price(me: u32) -> f32 {
    boons(me).map_or(1.0, |b| b.cheaper)
}

/// A volley of `me`, about to be fired, made better by her bugs; what they add comes last.
pub fn better(me: u32, out: &mut Vec<Shot>, rng: &mut Rng) {
    if let Some(b) = boons(me) {
        improve(b, out, rng);
    }
}

fn improve(b: Boons, out: &mut Vec<Shot>, rng: &mut Rng) {
    let fired = out.len();
    for (i, s) in out.iter_mut().enumerate() {
        s.damage *= b.power;
        let plain = matches!(s.form, form::SMALL | form::TINY | form::MEDIUM | form::CIRCLE | form::SCALE | form::RICE | form::OVAL);
        if b.butterflies && plain && i % 2 == 0 {
            s.form = form::BUTTERFLY;
            s.color = crate::items::color::BLUE;
            s.damage *= 1.2;
        }
        if b.burns && s.special == 0 && i % 3 == 0 {
            s.special = special::IGNITE;
        }
        if b.doubles && i % 4 == 3 {
            s.damage *= 2.0;
        }
        if b.quick && s.laser == 0 {
            s.motion = s.motion * 1.25;
            s.first_speed *= 1.25;
            s.limit *= 1.25;
        }
    }
    for i in 0..b.extra.min(4 * fired) {
        let mut s = out[i % fired].clone();
        if s.laser != 0 {
            continue;
        }
        let speed = s.motion.length();
        let off = v3(rng.float() as f64 - 0.5, rng.float() as f64 - 0.5, rng.float() as f64 - 0.5) * 0.3;
        if s.angle.length() < 1e-6 {
            continue;
        }
        s.angle = (s.angle.normalize() + off).normalize();
        s.motion = s.angle * speed;
        s.form = form::RICE;
        s.color = crate::items::color::GREEN;
        s.size = 0.25;
        s.special = 0;
        s.damage *= 0.5;
        out.push(s);
    }
}

/// She hit `victim` for `amount`: some of them go and sting it.
pub fn struck(causing: i32, victim: u32, amount: f32) {
    if causing <= 0 || causing as u32 == victim || amount <= 0.0 {
        return;
    }
    let Ok(mut s) = STATE.lock() else { return };
    let s = &mut *s;
    let Some(uuid) = s.hers.get(&(causing as u32)).copied() else { return };
    let Some(b) = s.by.get_mut(&uuid) else { return };
    let bleeds = Venom::Effect("lunatic:bleeding", 0, BLEEDS);
    let working = b.working();
    if let Some(i) = working.iter().position(|k| *k == bugs::BLOOD_MOSQUITO)
        && s.now >= b.sip_at
    {
        b.sip_at = s.now + SIPS;
        b.spend(i);
        s.heals.push((uuid, SIP));
    }
    if working.iter().any(|k| job(*k) == Job::Bleed) && !s.stings.contains(&(victim, bleeds)) {
        s.stings.push((victim, bleeds));
    }
    if amount <= HARD || b.kinds.is_empty() || s.now < b.sting_at {
        return;
    }
    let mut stingers: Vec<usize> = (0..working.len()).filter(|i| job(working[*i]) == Job::Sting).collect();
    if stingers.is_empty() {
        return;
    }
    b.sting_at = s.now + STING_REST;
    let first = s.rng.int(stingers.len() as u32) as usize;
    stingers.rotate_left(first);
    stingers.truncate(1 + s.rng.int(3) as usize);
    b.dives = stingers.iter().map(|i| (*i as u8, victim, s.now + DIVE)).collect();
    for i in stingers {
        b.does(i);
        s.stings.extend(venom(b.kinds[i]).iter().map(|v| (victim, *v)));
    }
}

/// What scavengers give her for one kill: health, experience, more bugs, and whether it bursts.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Spoils {
    heals: f32,
    xp: u32,
    bugs: u8,
    bursts: bool,
}

fn spoils(kind: u8) -> Spoils {
    match kind {
        bugs::COCKROACH => Spoils { heals: 2.0, ..Default::default() },
        bugs::LEAFCUTTER_ANT => Spoils { xp: 5, ..Default::default() },
        bugs::ANT_QUEEN => Spoils { xp: 5, bugs: 1, ..Default::default() },
        bugs::GOLDEN_COCKROACH => Spoils { heals: 6.0, xp: 30, bursts: true, ..Default::default() },
        _ => Spoils::default(),
    }
}

impl Bugs {
    /// Something of hers died: some that scavenge see to it.
    fn scavenge(&mut self, rng: &mut Rng) -> Vec<u8> {
        let working = self.working();
        let mut who: Vec<usize> = (0..working.len()).filter(|i| job(working[*i]) == Job::Scavenge).collect();
        if who.is_empty() {
            return Vec::new();
        }
        let first = rng.int(who.len() as u32) as usize;
        who.rotate_left(first);
        who.truncate(AT_ONCE);
        who.sort_unstable();
        who.into_iter().rev().map(|i| self.spend(i)).collect()
    }
}

/// `victim` died by `causing`.
pub fn fell(host: &mut dyn ServerHost, causing: i32, victim: u32) {
    if causing <= 0 || causing as u32 == victim {
        return;
    }
    let me = causing as u32;
    let all = {
        let Ok(mut s) = STATE.lock() else { return };
        let s = &mut *s;
        let Some(b) = s.hers.get(&me).copied().and_then(|id| s.by.get_mut(&id)) else { return };
        let all: Vec<Spoils> = b.scavenge(&mut s.rng).into_iter().map(spoils).collect();
        for _ in 0..all.iter().map(|x| x.bugs).sum() {
            if b.place() {
                b.come(&mut s.rng);
            }
        }
        all
    };
    if all.is_empty() {
        return;
    }
    let Some(p) = host.casters().into_iter().find(|p| p.entity_id == causing) else { return };
    let heals: f32 = all.iter().map(|x| x.heals).sum();
    if heals > 0.0
        && let Some(living) = host.entity(me).and_then(|e| host.living(e))
    {
        living.heal(host, heals);
    }
    let xp: u32 = all.iter().map(|x| x.xp).sum();
    if xp > 0
        && let Some(player) = host.player(p.uuid)
    {
        player.give_experience_points(host, xp);
    }
    if all.iter().any(|x| x.bursts)
        && let Some(at) = host.entity(victim).and_then(|e| e.position(host)).map(V3::from_array)
    {
        crate::fire_now(&p.dimension, me, |f| {
            for i in 0..12 {
                let way = angle(30.0 * i as f32, 0.0);
                let d = shot_full(form::SCALE, crate::items::color::YELLOW, 0.35, 6.0, 0, 30, 0);
                f.shot(at + v3(0.0, 0.8, 0.0) + way * 0.4, way, 0.0, 0.7, 1.1, 0.03, V3::ZERO, d);
            }
        });
    }
    sound(host, &p, "minecraft:entity.silverfish.step", 1.4);
}

/// A shot of hers landed.
pub fn hit(shot: u32, victim: u32) {
    if let Ok(mut s) = STATE.lock()
        && s.ours.contains(&shot)
    {
        s.stings.push((victim, Venom::Effect("minecraft:poison", 0, POISON)));
        if let Some(uuid) = s.flies.remove(&shot) {
            s.stings.push((victim, Venom::Effect("minecraft:hunger", 0, HUNGERS)));
            s.meals.push((uuid, FLY_MEAL));
        }
    }
}

/// The same venom again on the same victim lasts longer.
fn together(stings: Vec<(u32, Venom)>) -> Vec<(u32, Venom)> {
    let mut out: Vec<(u32, Venom)> = Vec::new();
    for (victim, v) in stings {
        let same = out.iter_mut().filter(|o| o.0 == victim).find_map(|o| match (&mut o.1, v) {
            (Venom::Effect(a, l, t), Venom::Effect(b, m, n)) if *a == b && *l == m => Some((t, n)),
            (Venom::Burns(t), Venom::Burns(n)) | (Venom::Freezes(t), Venom::Freezes(n)) => Some((t, n)),
            _ => None,
        });
        match same {
            Some((t, n)) => *t += n,
            None => out.push((victim, v)),
        }
    }
    out
}

fn sting(host: &mut dyn ServerHost, victim: u32, venom: Venom) {
    let Some(e) = host.entity(victim) else { return };
    let Some(living) = host.living(e).filter(|l| l.health(host).is_some_and(|h| h > 0.0)) else { return };
    match venom {
        Venom::Effect(id, level, ticks) => {
            if let Some(key) = host.effect_key(id) {
                living.add_effect(host, &ActiveEffect::new(key, ticks, i32::from(level), false, true, true));
            }
        }
        Venom::Burns(ticks) => {
            if e.fire_immune(host) != Some(true) {
                let _ = e.set_remaining_fire_ticks(host, ticks);
            }
        }
        Venom::Shoved(her) => {
            let (Some(at), Some(from)) = (e.position(host), host.entity(her).and_then(|h| h.position(host))) else { return };
            let away = V3::from_array(at) - V3::from_array(from);
            let flat = v3(away.x, 0.0, away.z);
            if away.length() < SHOVES && flat.length() > 0.01 {
                let push = flat * (SHOVE / flat.length());
                let _ = e.set_velocity(host, [push.x, 0.35, push.z]);
            }
        }
        // Frozen through from 140 on, and it thaws two a tick.
        Venom::Freezes(ticks) => {
            let _ = e.set_ticks_frozen(host, 140 + 2 * ticks);
        }
    }
}

/// Whether the spell must still wait: then she is told.
fn waits(host: &mut dyn ServerHost, p: &Caster, gather: bool, now: u64) -> bool {
    let ready = STATE.lock().ok().and_then(|s| s.ready.get(&(p.uuid, gather)).copied()).unwrap_or(0);
    let wait = p.game_mode != 1 && !p.rested && now < ready;
    if wait {
        let name = if gather { "Gather Bugs" } else { "Night Bug Storm" };
        host.action_bar(p.uuid, Text::literal(format!("{name} recharging: {}s", (ready - now).div_ceil(20))));
    }
    wait
}

fn rest(p: &Caster, gather: bool, until: u64) {
    if let Ok(mut s) = STATE.lock() {
        s.ready.insert((p.uuid, gather), until);
    }
}

fn count(p: &Caster) -> usize {
    STATE.lock().ok().and_then(|s| s.by.get(&p.uuid).map(Bugs::many)).unwrap_or(0)
}

/// How many a call brings with `room` for so many, and the PE they cost; `pe` is what her heart has,
/// awake.
fn called(room: usize, pe: Option<usize>) -> (usize, usize) {
    let plain = CALLED.min(room);
    let more = CALLED_AWAKE.min(room - plain).min(pe.unwrap_or(0) / CALLED_PE);
    (plain + more, more * CALLED_PE)
}

fn gather(host: &mut dyn ServerHost, p: &Caster, now: u64) {
    if waits(host, p, true, now) {
        return;
    }
    if count(p) >= MOST {
        host.action_bar(p.uuid, Text::literal(format!("All {MOST} bugs you can have are here")));
        return;
    }
    if !pay_levels(host, p, GATHER_TENTHS, GATHER_LEVELS) {
        host.action_bar(p.uuid, Text::literal("Needs experience or VEXP"));
        return;
    }
    if p.game_mode != 1 {
        hunger(host, p, GATHER_HUNGER);
    }
    let me = p.entity_id as u32;
    let free = p.free || p.game_mode == 1;
    let pe = has_tag(host, me, "gensokyo_flight.heart_awake").then(|| if free { usize::MAX } else { crate::tome::pe_now(host, me).max(0) as usize });
    let (come, cost) = called(MOST.saturating_sub(count(p)), pe);
    if cost > 0 && !free && let Some(e) = host.entity(me) {
        let _ = e.add_tag(host, &format!("gensokyo_flight.pe_cost.{}", cost * 10));
    }
    if let Ok(mut s) = STATE.lock() {
        let s = &mut *s;
        if let Some(b) = s.by.get_mut(&p.uuid) {
            for _ in 0..come {
                b.place();
                b.come(&mut s.rng);
            }
        }
    }
    rest(p, true, now + GATHER_REST);
    sound(host, p, "minecraft:block.beehive.exit", 1.1);
    host.action_bar(p.uuid, Text::literal(format!("Bugs: {} of {MOST}", count(p))));
}

fn fire(host: &mut dyn ServerHost, p: &Caster, now: u64) {
    if waits(host, p, false, now) {
        return;
    }
    if !STATE.lock().is_ok_and(|s| s.by.get(&p.uuid).is_some_and(|b| b.working().iter().any(|k| matches!(job(*k), Job::Shoot | Job::Done)))) {
        host.action_bar(p.uuid, Text::literal("No butterflies or fireflies to send, and no spent bugs: gather some first"));
        return;
    }
    if !pay_levels(host, p, FIRE_TENTHS, FIRE_LEVELS) {
        host.action_bar(p.uuid, Text::literal("Needs experience or VEXP"));
        return;
    }
    if p.game_mode != 1 {
        hunger(host, p, FIRE_HUNGER);
    }
    let me = p.entity_id as u32;
    let boost = spell_boost(host, me);
    let gone = STATE
        .lock()
        .ok()
        .and_then(|mut s| {
            Some(s.by.get_mut(&p.uuid)?.storm())
        })
        .unwrap_or_default();
    let from = V3::from_array(p.position) + v3(0.0, f64::from(p.eye_height) - 0.1, 0.0) + angle(p.yaw, p.pitch) * 0.8;
    let n = gone.len() as f32;
    let mut flies = Vec::new();
    let ids = crate::fire_now(&p.dimension, me, |f| {
        for (i, (kind, empty)) in gone.iter().enumerate() {
            let s = if *empty { EMPTY_SENT } else { sent(*kind) };
            let aside = (i as f32 - (n - 1.0) / 2.0) * 7.0;
            let up = (f.rng.float() - 0.5) * 10.0;
            let way = angle(p.yaw + aside, (p.pitch + up).clamp(-90.0, 90.0));
            let delay = (i as i32 % 4) * 2;
            let (shape, tint) = form::of_bug(*kind);
            let bug = shot_full(shape, tint, 0.5, s.damage * boost, delay, delay + 50, s.special);
            if *kind == bugs::FLY {
                flies.push(f.out.len());
            }
            f.shot(from, way, 0.0, s.speed, s.speed + 0.5, 0.03, V3::ZERO, bug);
            let (many, shape, tint, harm) = s.beside;
            for k in 1..=many as i32 {
                let trail = shot_full(shape, tint, 0.2, harm * boost, delay + 2 * k, delay + 45, 0);
                let off = angle(p.yaw + aside + (f.rng.float() - 0.5) * (4.0 * many as f32), (p.pitch + up).clamp(-90.0, 90.0));
                f.shot(from, off, 0.0, 0.8, 1.2, 0.03, V3::ZERO, trail);
            }
        }
    });
    if let Ok(mut s) = STATE.lock() {
        if s.ours.len() > 4096 {
            s.ours.clear();
            s.flies.clear();
        }
        s.flies.extend(flies.iter().filter_map(|i| Some((*ids.get(*i)?, p.uuid))));
        s.ours.extend(ids);
    }
    rest(p, false, now + FIRE_REST);
    sound(host, p, "minecraft:entity.bee.loop_aggressive", 1.4);
    host.action_bar(p.uuid, Text::literal(format!("Bugs: {} of {MOST}", count(p))));
}

/// Each server tick.
pub fn tick(host: &mut dyn ServerHost) {
    let casters = host.casters();
    let now = {
        let Ok(mut s) = STATE.lock() else { return };
        s.now += 1;
        s.now
    };
    let mut shines = Vec::new();
    for p in &casters {
        let me = p.entity_id as u32;
        let tags = host.entity(me).and_then(|e| e.tags(host)).unwrap_or_default();
        let on = |tag: &str| tags.iter().any(|t| t == tag);
        let hers = on(HER_TAG) || on(ALL_TAG) || LENT_TAGS.iter().any(|t| on(t));
        // A lent spell alone calls bugs when it is cast, and no others come.
        let comes = !on(OFF_TAG) && (on(HER_TAG) || on(ALL_TAG) || on(LENT_TAGS[0]));
        let (asked, fired) = (on(GATHER_TAG), on(FIRE_TAG));
        if !hers || p.health <= 0.0 || p.game_mode == 3 {
            if let Ok(mut s) = STATE.lock() {
                s.by.remove(&p.uuid);
            }
        } else {
            let known = STATE.lock().is_ok_and(|s| s.by.get(&p.uuid).is_some_and(|b| b.me == me && b.dimension == p.dimension));
            let look = !known || (now + u64::from(me)) % 40 == 0;
            let live = look.then(|| {
                let at = p.position.map(|v| v.floor() as i32);
                let level = host.level(&p.dimension);
                let biome = level.and_then(|l| l.biome_at(host, at)).unwrap_or_default();
                let night = level.and_then(|l| l.day_time(host)).is_some_and(|t| t.rem_euclid(24000) >= 13000);
                (natives(&p.dimension, &biome, night), dragonflies(&p.dimension, &biome))
            });
            let most = host.entity(me).and_then(|e| host.living(e)).and_then(|l| l.max_health(host)).unwrap_or(20.0);
            let hurt = p.health < most * 0.5;
            let food = host.player(p.uuid).and_then(|e| e.food(host));
            let hungry = food.is_some_and(|f| f.level < 20 || f.saturation <= 18.0);
            let missing = food.is_some_and(|f| f.level < 20);
            let starving = food.is_some_and(|f| f.level < HUNGRY);
            let Ok(mut s) = STATE.lock() else { return };
            let s = &mut *s;
            let b = s.by.entry(p.uuid).or_insert_with(|| Bugs {
                me,
                dimension: String::new(),
                kinds: Vec::new(),
                natives: &[bugs::FIREFLY],
                next: now + 20,
                stop_at: 0,
                sting_at: 0,
                dives: Vec::new(),
                comes,
                hunts: false,
                catch_at: 0,
                feed_at: 0,
                sip_at: 0,
                flies: Vec::new(),
                grip: Vec::new(),
                done: Vec::new(),
                busy: Vec::new(),
                hunter_at: 0,
            });
            // Turned off: those about her go home.
            if b.comes && !comes {
                b.kinds.clear();
                b.done.clear();
                b.busy.clear();
                b.flies.clear();
                b.grip.clear();
                b.dives.clear();
            }
            b.comes = comes;
            b.me = me;
            if b.dimension != p.dimension {
                b.dimension = p.dimension.clone();
            }
            if let Some((live, hunts)) = live {
                b.natives = live;
                b.hunts = hunts;
                // A stranger here goes home, and one that lives here comes.
                if let Some(i) = (0..b.kinds.len()).find(|i| !live.contains(&b.kinds[*i]) && !stays(b.kinds[*i]) && !b.empty(*i)) {
                    let before = lasts(b.kinds[i]);
                    b.kinds[i] = pick(&mut s.rng, live, job(b.kinds[i]));
                    // It has as much left as the one it takes over from.
                    if let Some(n) = b.done.get_mut(i) {
                        *n = takes_over(*n, before, lasts(b.kinds[i]));
                    }
                }
            }
            b.hunt(now, &mut s.rng);
            if hurt && b.drink(now) {
                s.heals.push((p.uuid, DRAUGHT));
                s.meals.push((p.uuid, FLY_MEAL));
            }
            // What they hold goes first, so that her mosquitoes stay with her.
            if missing && let Some(meal) = b.hand(now) {
                s.meals.push((p.uuid, meal));
            } else if hungry && let Some(meal) = b.feed(now) {
                s.meals.push((p.uuid, meal));
            }
            if !comes || b.working().iter().filter(|k| job(**k) != Job::Done && !caught(**k)).count() >= COMPANY {
                b.next = now + COMES;
            } else if now >= b.next && b.place() {
                b.arrive(now, starving, &mut s.rng);
                b.next = now + COMES;
            }
            b.retire(now);
        }
        if (on(HER_TAG) || on(ALL_TAG)) && !on(OFF_TAG) && p.health > 0.0 && p.game_mode != 3 {
            let n = STATE.lock().ok().and_then(|s| s.by.get(&p.uuid).map(|b| b.kinds.iter().filter(|k| shining(**k)).count())).unwrap_or(0);
            shines.push(crate::glow::Shines { uuid: p.uuid, at: p.position, dimension: p.dimension.clone(), level: crate::glow::brightness(n) });
        }
        for (tag, asked) in [(GATHER_TAG, asked), (FIRE_TAG, fired)] {
            if asked && let Some(e) = host.entity(me) {
                let _ = e.remove_tag(host, tag);
            }
        }
        if hers && asked {
            gather(host, p, now);
        }
        if hers && fired {
            fire(host, p, now);
        }
    }
    crate::glow::tick(host, now, &shines);
    let meals = STATE.lock().map(|mut s| std::mem::take(&mut s.meals)).unwrap_or_default();
    let heals = STATE.lock().map(|mut s| std::mem::take(&mut s.heals)).unwrap_or_default();
    for (id, heal) in heals {
        let her = casters.iter().find(|p| p.uuid == id && p.health > 0.0).and_then(|p| host.entity(p.entity_id as u32));
        if let Some(living) = her.and_then(|e| host.living(e)) {
            living.heal(host, heal);
        }
    }
    for (id, meal) in meals {
        if let Some(player) = host.player(id) {
            let _ = player.feed(host, 1, meal);
        }
        if let Some(p) = casters.iter().find(|p| p.uuid == id) {
            sound(host, p, "minecraft:entity.frog.eat", 1.4);
            host.action_bar(p.uuid, Text::literal("Your bugs fed you: +1 hunger"));
        }
    }
    let (stings, stopped, swarms) = {
        let Ok(mut s) = STATE.lock() else { return };
        s.by.retain(|id, _| casters.iter().any(|p| p.uuid == *id));
        s.hers = s.by.iter().map(|(id, b)| (b.me, *id)).collect();
        let mut swarms: Vec<(String, Swarm)> = s
            .by
            .values()
            .map(|b| {
                let dives = b.dives.iter().map(|d| (d.0, d.1)).collect();
                (b.dimension.clone(), Swarm { owner: b.me, kinds: b.kinds.clone(), dives })
            })
            .collect();
        swarms.sort_by_key(|w| w.1.owner);
        (std::mem::take(&mut s.stings), std::mem::take(&mut s.stopped), swarms)
    };
    for (victim, venom) in together(stings) {
        sting(host, victim, venom);
    }
    for id in stopped {
        if let Some(p) = casters.iter().find(|p| p.uuid == id) {
            sound(host, p, "minecraft:entity.bee.hurt", 1.3);
        }
    }
    tell(host, &casters, &swarms);
}

/// Tells each player of the swarms in their dimension, when those change.
fn tell(host: &mut dyn ServerHost, casters: &[Caster], swarms: &[(String, Swarm)]) {
    if swarms.is_empty() && TOLD.lock().is_ok_and(|t| t.values().all(Vec::is_empty)) {
        return;
    }
    if let Ok(mut t) = TOLD.lock() {
        t.retain(|id, _| casters.iter().any(|p| p.uuid == *id));
    }
    for p in host.players().server_players() {
        let Some(c) = casters.iter().find(|c| c.uuid == p.uuid()) else { continue };
        let here: Vec<Swarm> = swarms.iter().filter(|(d, _)| *d == c.dimension).map(|(_, s)| s.clone()).collect();
        let bytes = bugs::encode(&here);
        if TOLD.lock().is_ok_and(|t| t.get(&p.uuid()).map_or(!bytes.is_empty(), |b| *b != bytes)) {
            let _ = p.send_payload(host, &mod_api::PayloadId(bugs::PAYLOAD.into()), mod_api::PayloadBytes(bytes.clone()));
            if let Ok(mut t) = TOLD.lock() {
                t.insert(p.uuid(), bytes);
            }
        }
    }
}

fn name(kind: u8) -> &'static str {
    match kind {
        0 => "Firefly",
        1 => "Honey Bee",
        2 => "Caterpillar",
        3 => "Grub",
        4 => "Monarch",
        5 => "Blue Morpho",
        6 => "Cabbage White",
        7 => "Emerald Peacock",
        10 => "Postman",
        11 => "Citrus Swallow",
        12 => "Speckled Wood",
        13 => "Gozora Azure",
        14 => "Atlas Moth",
        15 => "Brimstone Moth",
        16 => "Cicada",
        17 => "Fire Beetle",
        18 => "Tropical Bee",
        19 => "Icy Bee",
        20 => "Sinister Bee",
        21 => "End Bee",
        22 => "Icy Beetle",
        23 => "Fly",
        24 => "Tarantula Hawk",
        25 => "Nether Tarantula Hawk",
        26 => "Mosquito",
        27 => "Dragonfly",
        28 => "Glasswing",
        29 => "Zebra Swallowtail",
        30 => "Batesia",
        32 => "Cave Centipede",
        33 => "Gammaroach",
        34 => "Latticed Heath",
        35 => "Cockroach",
        36 => "Leafcutter Ant",
        37 => "Leafcutter Queen",
        38 => "Golden Cockroach",
        39 => "Robber Fly",
        40 => "Ground Beetle",
        41 => "Blood-Fed Mosquito",
        _ => "Bug",
    }
}

/// What `kinds` are and how many, by what they do: a line for each sort of work.
fn listed(kinds: &[u8], spent: &[u8]) -> String {
    let mut text = format!("{} of {MOST} bugs with you", kinds.len());
    let works = [
        (Job::Sting, "Stinging"),
        (Job::Shoot, "Danmaku"),
        (Job::Guard, "Guarding"),
        (Job::Scavenge, "Scavenging"),
        (Job::Hunt, "Hunting"),
        (Job::Bleed, "Bleeding"),
    ];
    let of = |work| kinds.iter().copied().filter(|k| job(*k) == work).collect::<Vec<u8>>();
    let mut all: Vec<(&str, Vec<u8>)> = works.iter().map(|(work, title)| (*title, of(*work))).collect();
    all.push(("Spent, soon gone", spent.to_vec()));
    for (title, those) in all {
        let mut each: Vec<(u8, usize)> = Vec::new();
        for k in &those {
            match each.iter_mut().find(|e| e.0 == *k) {
                Some(e) => e.1 += 1,
                None => each.push((*k, 1)),
            }
        }
        if !each.is_empty() {
            each.sort_by_key(|e| e.0);
            let each: Vec<String> = each.iter().map(|(k, n)| format!("{n} {}", name(*k))).collect();
            text.push_str(&format!("\n{title}: {}", each.join(", ")));
        }
    }
    text
}

/// The bugs about `player`, for her spell screen; nothing for who has none.
pub fn about(player: u128) -> String {
    STATE.lock().ok().and_then(|s| s.by.get(&player).map(Bugs::told)).unwrap_or_default()
}

impl Bugs {
    fn told(&self) -> String {
        let (spent, kinds): (Vec<usize>, Vec<usize>) = (0..self.kinds.len()).partition(|i| self.empty(*i));
        let those = |of: Vec<usize>| of.into_iter().map(|i| self.kinds[i]).collect::<Vec<u8>>();
        listed(&those(kinds), &those(spent))
    }
}

pub fn forget() {
    if let Ok(mut s) = STATE.lock() {
        *s = State::new();
    }
    if let Ok(mut t) = TOLD.lock() {
        t.clear();
    }
    bugs::clear();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_hit_is_ever_taken_whole() {
        use bugs::*;
        let near = |got: (Option<usize>, f32), i, left: f32| assert!(got.0 == i && (got.1 - left).abs() < 0.001, "{got:?}");
        near(stop(3.0, &[BEE, FIREFLY, ATLAS_MOTH, CATERPILLAR]), Some(3), 1.95);
        near(stop(30.0, &[MONARCH, BRIMSTONE_MOTH, ATLAS_MOTH, GRUB, BEE]), Some(2), 15.0);
        near(stop(5.0, &[FIREFLY]), Some(0), 4.25);
        near(stop(5.0, &[BEE, FIRE_BEETLE]), None, 5.0);
        near(stop(0.5, &[GAMMAROACH]), Some(0), 0.125);
        assert!(ALL.iter().all(|k| stops(*k) <= 0.75));
    }

    #[test]
    fn each_that_stings_has_a_venom_of_its_own() {
        use bugs::*;
        let all: Vec<u8> = ALL.into_iter().filter(|k| job(*k) == Job::Sting).collect();
        assert_eq!(all.len(), 10);
        for (i, a) in all.iter().enumerate() {
            assert_eq!(boon(*a), (0.0, 0.0));
            assert!(all[i + 1..].iter().all(|b| venom(*a) != venom(*b)), "{a}");
        }
        let two = together([BEE, BEE, FIRE_BEETLE].iter().flat_map(|k| venom(*k).iter().map(|v| (9, *v))).collect());
        assert_eq!(two, vec![(9, Venom::Effect("minecraft:poison", 0, 160)), (9, Venom::Burns(100))]);
    }

    #[test]
    fn butterflies_better_her_danmaku() {
        use bugs::*;
        let volley = || {
            let mut out = Vec::new();
            let mut rng = Rng::new(3);
            let mut f = crate::pattern::Fire { out: &mut out, rng: &mut rng };
            for _ in 0..6 {
                f.shot(V3::ZERO, v3(0.0, 0.0, 1.0), 0.0, 1.0, 1.0, 0.0, V3::ZERO, shot_full(form::SMALL, 0, 0.3, 10.0, 0, 50, 0));
            }
            out
        };
        assert_eq!(boons_of(&[BEE, CICADA, ATLAS_MOTH]), Boons { power: 1.0, cheaper: 1.0, butterflies: false, burns: false, quick: false, extra: 0, doubles: false });
        let most = boons_of(&[POSTMAN; 24]);
        assert!((most.power - 1.4).abs() < 1e-6 && most.cheaper >= 0.6);
        let mut out = volley();
        improve(boons_of(&[FIREFLY, FIREFLY]), &mut out, &mut Rng::new(1));
        assert!(out.len() == 6 && out.iter().all(|s| (s.damage - 10.4).abs() < 1e-3 && s.form == form::SMALL));
        let mut out = volley();
        improve(boons_of(&[BLUE_MORPHO, POSTMAN, EMERALD_PEACOCK, GOZORA_AZURE]), &mut out, &mut Rng::new(1));
        assert_eq!(out.len(), 8);
        assert!(out[..6].iter().any(|s| s.form == form::BUTTERFLY) && out[..6].iter().any(|s| s.form == form::SMALL));
        assert_eq!(out.iter().filter(|s| s.special == special::IGNITE).count(), 2);
        assert!((out[1].motion.length() - 1.25).abs() < 1e-6);
        assert!(out[6..].iter().all(|s| s.form == form::RICE && s.motion.length() > 1.2));
        improve(most, &mut Vec::new(), &mut Rng::new(1));
    }

    #[test]
    fn those_that_come_share_the_work() {
        let mut rng = Rng::new(9);
        let live = natives("minecraft:overworld", "minecraft:plains", true);
        let mut have = Vec::new();
        for _ in 0..24 {
            let bug = next(&mut rng, &have, live);
            have.push(bug);
        }
        for of in [Job::Sting, Job::Shoot, Job::Guard, Job::Scavenge] {
            assert_eq!(have.iter().filter(|k| job(**k) == of).count(), 6);
        }
        let wither = (0..4000).filter(|_| pick(&mut rng, live, Job::Sting) == bugs::SINISTER_BEE).count();
        assert!((600..1000).contains(&wither), "{wither}");
    }

    #[test]
    fn one_lost_leaves_the_others_their_dives() {
        let mut b = Bugs { me: 1, dimension: String::new(), comes: true, hunts: false, catch_at: 0, feed_at: 0, sip_at: 0, flies: vec![], grip: vec![], done: vec![], busy: vec![], hunter_at: 0, kinds: vec![1, 0, 1, 14], natives: &[1], next: 0, stop_at: 0, sting_at: 0, dives: vec![(0, 5, 9), (2, 5, 9)] };
        assert_eq!(b.lose(1), 0);
        assert_eq!(b.dives, vec![(0, 5, 9), (1, 5, 9)]);
        b.lose(0);
        assert_eq!((b.dives, b.kinds), (vec![(0, 5, 9)], vec![1, 14]));
    }

    fn swarm(me: u32, kinds: Vec<u8>) -> Bugs {
        Bugs { me, dimension: String::new(), comes: true, hunts: true, catch_at: 0, feed_at: 0, sip_at: 0, flies: vec![], grip: vec![], done: vec![], busy: vec![], hunter_at: 0, kinds, natives: &[1], next: 0, stop_at: 0, sting_at: 0, dives: vec![] }
    }

    #[test]
    fn dragonflies_catch_and_feed_her() {
        use bugs::*;
        let mut rng = Rng::new(4);
        let mut b = swarm(1, vec![DRAGONFLY]);
        for now in 1..=CATCHES {
            b.hunt(now, &mut rng);
        }
        assert_eq!(b.kinds.len(), 1);
        for now in CATCHES + 1..=CATCHES * 20 {
            b.hunt(now, &mut rng);
        }
        assert_eq!(b.kinds.len(), UNCALLED, "no more until she has called some");
        b.kinds.extend([BEE; COMPANY + 1]);
        for now in CATCHES * 20 + 1..=CATCHES * 40 {
            b.hunt(now, &mut rng);
        }
        assert_eq!(b.kinds.iter().filter(|k| caught(**k)).count(), LARDER);
        b.kinds = vec![FLY, DRAGONFLY, FLY, MOSQUITO];
        b.flies = vec![100, 500];
        // The mosquito first, however long the flies have been there.
        let late = 100 + FLY_HELD;
        assert_eq!(b.feed(late), Some(MOSQUITO_MEAL));
        assert_eq!(b.feed(late + 1), None);
        assert_eq!(b.feed(late + FEEDS), Some(FLY_MEAL));
        assert!(b.kinds == [DRAGONFLY, FLY] && b.flies == [500]);
        assert_eq!(b.feed(499 + FLY_HELD), None);
        assert_eq!(b.feed(500 + FLY_HELD), Some(FLY_MEAL));
        assert!(b.kinds == [DRAGONFLY] && b.empty(0) && b.flies.is_empty(), "it has fed her three times");
        // Without a dragonfly no one brings them, and none is caught.
        let mut b = swarm(1, vec![MOSQUITO, BEE]);
        (1..9999).for_each(|now| b.hunt(now, &mut rng));
        assert!(b.feed(9999).is_none() && b.kinds.len() == 2);
        assert_eq!(stop(9.0, &[DRAGONFLY, MOSQUITO, FLY]), (None, 9.0));
    }

    #[test]
    fn stingers_are_done_after_eight_and_dragonflies_after_three() {
        use bugs::*;
        let mut b = swarm(1, vec![MONARCH, BEE, TROPICAL_BEE]);
        (0..7).for_each(|_| { b.does(1); });
        b.retire(5);
        assert_eq!(b.kinds.len(), 3);
        b.does(1);
        b.retire(10);
        b.retire(9 + EMPTY_STAYS);
        assert!(b.kinds.len() == 3 && b.empty(1) && b.many() == 2, "it stays a while");
        b.dives = vec![(1, 9, 20 + EMPTY_STAYS)];
        b.retire(10 + EMPTY_STAYS);
        assert_eq!(b.kinds.len(), 3, "it comes back first");
        b.retire(20 + EMPTY_STAYS);
        assert!(b.kinds == [MONARCH, TROPICAL_BEE] && b.done == [0, 0]);
        // Two dragonflies: the first is done after its three, and the other goes on.
        let mut b = swarm(1, vec![DRAGONFLY, DRAGONFLY, MOSQUITO, MOSQUITO, MOSQUITO, MOSQUITO]);
        for n in 1..=3 {
            assert!(b.feed(n * FEEDS).is_some());
        }
        assert!(b.kinds == [DRAGONFLY, DRAGONFLY, MOSQUITO] && b.many() == 2);
        assert!(b.feed(4 * FEEDS).is_some() && b.kinds == [DRAGONFLY; 2] && b.many() == 1);
    }

    #[test]
    fn the_spell_screen_lists_them() {
        use bugs::*;
        assert_eq!(listed(&[MONARCH, BEE, MONARCH, DRAGONFLY], &[]), "4 of 24 bugs with you\nStinging: 1 Honey Bee\nDanmaku: 2 Monarch\nHunting: 1 Dragonfly");
        assert_eq!(listed(&[BEE], &[BEE, BEE]), "1 of 24 bugs with you\nStinging: 1 Honey Bee\nSpent, soon gone: 2 Honey Bee");
        assert!(ALL.iter().all(|k| name(*k) != "Bug"));
    }

    #[test]
    fn a_dragonfly_comes_to_feed_her() {
        use bugs::*;
        let mut rng = Rng::new(9);
        let hunters = |b: &Bugs| b.working().iter().filter(|k| job(**k) == Job::Hunt).count();
        let mut b = Bugs { natives: &[BEE, MONARCH, GRUB], ..swarm(1, vec![BEE, MONARCH]) };
        b.arrive(1, true, &mut rng);
        (0..30).for_each(|_| b.arrive(2, true, &mut rng));
        assert_eq!(hunters(&b), 1, "that one only");
        b.kinds.truncate(3);
        // No place for a catch: it is given to her from its grip, three times, and then it leaves.
        let mut fed = 0;
        for now in 3..=HUNTER_COMES {
            if hunters(&b) == 0 { break }
            b.hunt(now, &mut rng);
            fed += usize::from(b.hand(now).is_some());
        }
        assert!(fed >= 3 && hunters(&b) == 0, "{fed}");
        b.arrive(HUNTER_COMES, true, &mut rng);
        assert_eq!(hunters(&b), 0, "none until the next are due");
        b.arrive(HUNTER_COMES + 1, true, &mut rng);
        assert_eq!(hunters(&b), 1);
        // Not hungry, only now and then; and never where none live.
        let come = |hunts, hungry, rng: &mut Rng| (0..4000).filter(|_| { let mut b = Bugs { hunts, ..swarm(1, vec![]) }; b.arrive(1, hungry, rng); hunters(&b) > 0 }).count();
        assert!((400..600).contains(&come(true, false, &mut rng)) && come(true, true, &mut rng) == 4000 && come(false, true, &mut rng) == 0);
    }

    #[test]
    fn those_with_nothing_to_do_go_home() {
        use bugs::*;
        let queen = best(Job::Sting).unwrap();
        let mut b = swarm(1, vec![BEE, MONARCH, COCKROACH, queen, BEE]);
        b.retire(10);
        b.does(4);
        b.retire(500);
        b.retire(10 + IDLE);
        assert!(b.kinds == [MONARCH, queen, BEE] && b.busy.len() == 3, "{:?}", b.kinds);
        b.retire(500 + IDLE);
        assert_eq!(b.kinds, [MONARCH, queen]);
        assert_eq!((takes_over(4, 8, 16), takes_over(12, 16, 8), takes_over(0, 8, 8)), (8, 6, 0));
    }

    #[test]
    fn the_rare_last_longer() {
        use bugs::*;
        let mut b = swarm(1, vec![MONARCH, BLUE_MORPHO, SINISTER_BEE]);
        assert_eq!((b.spend(1), b.spend(0)), (BLUE_MORPHO, MONARCH));
        assert_eq!(b.working(), [EMPTY, BLUE_MORPHO, SINISTER_BEE]);
        (0..8).for_each(|_| { b.does(2); });
        b.spend(1);
        assert_eq!(b.many(), 2);
        b.spend(1);
        (8..16).for_each(|_| { b.does(2); });
        assert!(b.many() == 0 && b.kinds.len() == 3);
        b.retire(1);
        b.retire(1 + EMPTY_STAYS);
        assert!(b.kinds.is_empty());
    }

    #[test]
    fn a_storm_sends_the_spent_too_and_they_strengthen_nothing() {
        use bugs::*;
        let mut b = swarm(1, vec![BEE, MONARCH, BLUE_MORPHO, GRUB, COCKROACH]);
        (0..8).for_each(|_| { b.does(0); });
        b.spend(3);
        assert_eq!(b.storm(), [(GRUB, true), (BLUE_MORPHO, false), (MONARCH, false), (BEE, true)]);
        assert_eq!(b.kinds, [BLUE_MORPHO, COCKROACH]);
        assert!(ALL.iter().all(|k| { let (f, c) = form::of_bug(*k); form::bug(f, c) == Some(*k) }) && form::bug(form::SILVER, 0).is_none());
        assert!(EMPTY_SENT.beside.0 == 0 && boon(EMPTY) == (0.0, 0.0) && stops(EMPTY) == 0.0);
        b.spend(0);
        b.spend(0);
        assert_eq!(boons_of(&b.working()).power, 1.0);
        // Danmaku bugs go first; the spent take what places are left.
        let mut b = swarm(1, [vec![GRUB; 3], vec![MONARCH; 7]].concat());
        (0..3).for_each(|i| { b.spend(i); });
        let sent = b.storm();
        assert!(sent.len() == VOLLEY && sent.iter().filter(|s| s.1).count() == 1 && b.kinds == [GRUB; 2]);
        // And they make way for others.
        b.kinds.resize(MOST, BEE);
        assert!(b.place() && b.kinds.len() == MOST - 1 && b.place() && b.kinds.len() == MOST - 1);
    }

    #[test]
    fn each_job_has_one_that_hardly_ever_comes() {
        let mut rng = Rng::new(21);
        let live = natives("minecraft:overworld", "minecraft:plains", true);
        for of in [Job::Sting, Job::Shoot, Job::Guard, Job::Scavenge, Job::Hunt] {
            let from: &[u8] = if of == Job::Hunt { &[bugs::DRAGONFLY] } else { live };
            let n = (0..8000).filter(|_| super_rare(pick(&mut rng, from, of))).count();
            assert!((130..280).contains(&n), "{of:?} {n}");
            let k = best(of).unwrap();
            assert!(job(k) == of && lasts(k) >= 6 && stays(k) && bugs::ALL.contains(&k));
            // The best of a job outlasts the rare ones, and they the rest.
            assert!(bugs::ALL.iter().filter(|o| job(**o) == of && **o != k).all(|o| lasts(*o) < lasts(k)));
        }
        assert_eq!(stop(20.0, &[bugs::GRUB, bugs::GAMMAROACH]), (Some(1), 5.0));
        assert!(rare(bugs::CAVE_CENTIPEDE) && !bites(bugs::CAVE_CENTIPEDE).is_empty());
    }

    #[test]
    fn scavengers_give_her_something_and_leave_in_the_end() {
        use bugs::*;
        let mut rng = Rng::new(2);
        let mut b = swarm(1, vec![BEE, COCKROACH, LEAFCUTTER_ANT, ANT_QUEEN, GOLDEN_COCKROACH]);
        for n in 0..20 {
            assert!(b.scavenge(&mut rng).len() <= AT_ONCE, "{n}");
        }
        assert!(!b.working().contains(&COCKROACH) && b.working().contains(&BEE));
        (0..20).for_each(|_| { b.scavenge(&mut rng); });
        assert!(b.many() == 1 && !b.empty(0) && b.scavenge(&mut rng).is_empty());
        assert!(ALL.iter().all(|k| (spoils(*k) != Spoils::default()) == (job(*k) == Job::Scavenge)));
    }

    #[test]
    fn a_call_brings_three_and_pe_buys_three_more() {
        assert_eq!((called(24, None), called(24, Some(0)), called(24, Some(2)), called(24, Some(12))), ((3, 0), (3, 0), (5, 2), (6, 3)));
        assert_eq!((called(2, Some(12)), called(4, Some(12))), ((2, 0), (4, 1)));
    }

    #[test]
    fn with_no_place_left_they_hold_what_they_catch() {
        use bugs::*;
        let mut rng = Rng::new(5);
        let mut b = swarm(1, [vec![DRAGONFLY; 2], vec![BEE; MOST - 2]].concat());
        (1..=CATCHES * 20).for_each(|now| b.hunt(now, &mut rng));
        assert!(b.kinds.len() == MOST && b.grip.len() == 2, "one each, and no place taken");
        // Given to her as she is, a fly too, and the dragonfly's third time is its last.
        b.grip = vec![FLY, BLOOD_MOSQUITO];
        let late = CATCHES * 21;
        assert_eq!((b.hand(late), b.hand(late + 1), b.hand(late + FEEDS)), (Some(FLY_MEAL), None, None));
        assert!(b.drink(late + FEEDS) && b.grip.is_empty());
        // A place free: it lets go. And one gone takes its catch with it.
        b.grip = vec![MOSQUITO];
        b.lose(5);
        b.catch_at = late * 2;
        b.hunt(late + FEEDS, &mut rng);
        assert!(b.grip.is_empty() && b.kinds.last() == Some(&MOSQUITO));
        b.grip = vec![FLY, FLY];
        b.kinds.retain(|k| *k == BEE);
        b.hunt(late + FEEDS, &mut rng);
        assert!(b.grip.is_empty() && !b.kinds.contains(&FLY));
    }

    #[test]
    fn robber_flies_bring_beetles_and_some_mosquitoes_are_full() {
        use bugs::*;
        let mut rng = Rng::new(8);
        let mut caught_by = |hunter| {
            let mut n = [0; 4];
            for _ in 0..4000 {
                let mut b = swarm(1, vec![hunter]);
                b.catch_at = 1;
                b.hunt(1, &mut rng);
                n[[MOSQUITO, FLY, GROUND_BEETLE, BLOOD_MOSQUITO].iter().position(|k| *k == b.kinds[1]).unwrap()] += 1;
                assert_eq!(b.flies.len(), usize::from(held(b.kinds[1]).is_some()));
            }
            n
        };
        let (plain, robber) = (caught_by(DRAGONFLY), caught_by(ROBBER_FLY));
        assert!(plain[2] == 0 && robber[2] > 1000 && (120..290).contains(&plain[3]) && (120..290).contains(&robber[3]), "{plain:?} {robber:?}");
        // A beetle after a minute, before the flies; the full one only when she is hurt.
        let mut b = swarm(1, vec![FLY, ROBBER_FLY, GROUND_BEETLE, BLOOD_MOSQUITO, MOSQUITO]);
        b.flies = vec![1, 100];
        let late = 100 + FLY_HELD;
        assert_eq!(b.feed(99 + BEETLE_HELD), Some(MOSQUITO_MEAL));
        assert_eq!(b.feed(late), Some(BEETLE_MEAL));
        assert_eq!(b.flies, [1]);
        assert_eq!(b.feed(late + FEEDS), Some(FLY_MEAL));
        assert_eq!(b.feed(late + 2 * FEEDS), None);
        assert!(b.drink(late + 2 * FEEDS) && b.kinds == [ROBBER_FLY] && !b.empty(0) && !b.drink(late + 9 * FEEDS));
        // A beetle stings, and leaves as the others do.
        let mut b = swarm(1, vec![FLY, GROUND_BEETLE]);
        b.flies = vec![1, 2];
        (0..8).for_each(|_| { b.does(1); });
        b.retire(1);
        b.retire(1 + EMPTY_STAYS);
        assert!(b.kinds == [FLY] && b.flies == [1]);
    }

    #[test]
    fn a_full_mosquito_heals_her_as_she_hits() {
        {
            let mut s = STATE.lock().unwrap();
            s.by.insert(7, swarm(66_012, vec![bugs::BLOOD_MOSQUITO]));
            s.hers.insert(66_012, 7);
        }
        struck(66_012, 80, 1.0);
        struck(66_012, 80, 1.0);
        let mut s = STATE.lock().unwrap();
        assert_eq!(s.heals.iter().filter(|h| h.0 == 7).count(), 1);
        assert!(s.stings.iter().any(|x| x.0 == 80) && s.by[&7].done == [1]);
        s.heals.clear();
        s.stings.retain(|x| x.0 != 80);
    }

    #[test]
    fn dragonflies_are_somewhat_rare() {
        let mut rng = Rng::new(11);
        let come = |hunts, rng: &mut Rng| {
            (0..4000).filter(|_| { let mut b = Bugs { hunts, ..swarm(1, vec![]) }; b.come(rng); job(b.kinds[0]) == Job::Hunt }).count()
        };
        assert!((400..600).contains(&come(true, &mut rng)) && come(false, &mut rng) == 0);
        assert!(dragonflies("minecraft:overworld", "minecraft:swamp") && !dragonflies("minecraft:overworld", "minecraft:desert") && !dragonflies("minecraft:the_nether", ""));
    }

    #[test]
    fn a_mosquito_makes_any_hit_bleed_and_stays() {
        {
            let mut s = STATE.lock().unwrap();
            s.by.insert(6, swarm(66_011, vec![bugs::MOSQUITO, bugs::MOSQUITO]));
            s.hers.insert(66_011, 6);
            s.ours.insert(77_001);
            s.flies.insert(77_001, 6);
        }
        struck(66_011, 70, 1.0);
        struck(66_011, 70, 9.0);
        hit(77_001, 71);
        hit(77_001, 71);
        let mut s = STATE.lock().unwrap();
        let on = |s: &State, v: u32, id: &str| s.stings.iter().filter(|x| x.0 == v && matches!(x.1, Venom::Effect(e, ..) if e == id)).count();
        assert_eq!((on(&s, 70, "lunatic:bleeding"), on(&s, 71, "minecraft:hunger")), (1, 1));
        assert!(s.meals == [(6, FLY_MEAL)] && s.by[&6].kinds.len() == 2);
        s.meals.clear();
        s.stings.retain(|x| x.0 != 70 && x.0 != 71);
    }

    #[test]
    fn every_biome_has_bugs_and_the_right_ones() {
        let over = "minecraft:overworld";
        for biome in ["minecraft:plains", "minecraft:swamp", "minecraft:jungle", "minecraft:snowy_plains", "minecraft:cherry_grove", "x:odd", ""] {
            for night in [false, true] {
                let n = natives(over, biome, night);
                assert!(!n.is_empty() && !n.contains(&8) && !n.contains(&9) && n.iter().all(|k| bugs::ALL.contains(k) && !super_rare(*k)));
                assert!([Job::Sting, Job::Shoot, Job::Guard].iter().all(|j| n.iter().any(|k| job(*k) == *j)), "{biome} {night}");
            }
        }
        assert!(natives(over, "minecraft:snowy_plains", false).contains(&bugs::ICE_BEETLE));
        assert!(natives(over, "minecraft:meadow", false).contains(&bugs::BEE));
        assert!(natives(over, "minecraft:deep_dark", false).contains(&bugs::GRUB));
        assert!(natives("minecraft:the_end", "minecraft:the_end", false).contains(&bugs::END_BEE));
    }

    #[test]
    fn they_join_a_hard_hit_of_hers_only() {
        let bug = |me| Bugs { me, dimension: String::new(), comes: true, hunts: false, catch_at: 0, feed_at: 0, sip_at: 0, flies: vec![], grip: vec![], done: vec![], busy: vec![], hunter_at: 0, kinds: vec![1; 3], natives: &[1], next: 0, stop_at: 0, sting_at: 0, dives: vec![] };
        {
            let mut s = STATE.lock().unwrap();
            s.by.insert(5, bug(66_001));
            s.hers.insert(66_001, 5);
        }
        struck(66_001, 7, 1.0);
        struck(66_002, 7, 9.0);
        assert!(!STATE.lock().unwrap().stings.iter().any(|x| x.0 == 7));
        struck(66_001, 7, 6.0);
        struck(66_001, 7, 6.0);
        let s = STATE.lock().unwrap();
        assert_eq!(s.stings.iter().filter(|x| x.0 == 7).count(), s.by[&5].dives.len());
        assert!((1..=3).contains(&s.by[&5].dives.len()));
        // What isn't hers is hurt as ever.
        drop(s);
        assert_eq!(guarded(66_009, 7, "minecraft:mob_attack", 5.0), 5.0);
    }
}
