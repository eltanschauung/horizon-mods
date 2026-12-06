//! Forestry 1.7.10's bee genetics and beekeeping, ported from its classes (`Bee`, `BeeGenome`,
//! `BeekeepingLogic`, `BeeMutation`, the housing modifiers) in the Normal beekeeping mode. No game
//! here: the game side is `housing.rs` and `bees.rs`.
//!
//! - A genome is 13 chromosomes of two alleles each; the active allele is the primary unless it
//!   is recessive and the secondary dominant.
//! - A princess with a drone becomes a queen after 100 ticks.
//! - A queen works when the climate, the time of day, the weather, the sky and the flowers in her
//!   territory suit her. Every 550 ticks she produces and ages; when her health is gone she leaves
//!   a princess and as many drones as her fertility, each bred from her genome and her mate's, with
//!   a chance of mutating.

use mod_api::{Compound, Tag};

use crate::species::{EFFECTS, FERTILITY, FLOWERING, FLOWERS, LIFESPAN, MUTATIONS, SPECIES, SPEED, TERRITORY, TOLERANCE};

pub struct Species {
    pub uid: &'static str,
    pub name: &'static str,
    pub binomial: &'static str,
    pub branch: &'static str,
    pub dominant: bool,
    pub primary: u32,
    pub secondary: u32,
    /// The species' own alleles, by chromosome.
    pub template: [u8; CHROMOSOMES],
    /// Item id and chance a work cycle.
    pub products: &'static [(&'static str, f32)],
    /// Made only while the bee is jubilant.
    pub specialties: &'static [(&'static str, f32)],
    /// Index into [`TEMPERATURES`].
    pub temperature: u8,
    /// Index into [`HUMIDITIES`].
    pub humidity: u8,
    /// Jubilant only with no other creature in its territory (Forestry's hermit jubilance).
    pub hermit: bool,
    pub secret: bool,
}

/// What a mutation needs besides its two parents.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Restrict {
    None,
    /// A Forge biome type: `forest`, `plains` or `nether`.
    Biome(&'static str),
    /// From month and day to month and day, the year round.
    Date(u32, u32, u32, u32),
    /// Temperatures from and to (indices into [`TEMPERATURES`]), and a humidity or -1 for any.
    Climate(u8, u8, i8),
}

pub struct Mutation {
    pub a: usize,
    pub b: usize,
    pub result: usize,
    /// Percent.
    pub chance: u32,
    pub restrict: Restrict,
}

pub const CHROMOSOMES: usize = 13;
pub const C_SPECIES: usize = 0;
pub const C_SPEED: usize = 1;
pub const C_LIFESPAN: usize = 2;
pub const C_FERTILITY: usize = 3;
pub const C_TEMPERATURE_TOLERANCE: usize = 4;
pub const C_NOCTURNAL: usize = 5;
pub const C_HUMIDITY_TOLERANCE: usize = 6;
pub const C_TOLERANT_FLYER: usize = 7;
pub const C_CAVE_DWELLING: usize = 8;
pub const C_FLOWER_PROVIDER: usize = 9;
pub const C_FLOWERING: usize = 10;
pub const C_TERRITORY: usize = 11;
pub const C_EFFECT: usize = 12;

pub const TEMPERATURES: [&str; 7] = ["None", "Icy", "Cold", "Normal", "Warm", "Hot", "Hellish"];
pub const HUMIDITIES: [&str; 3] = ["Arid", "Normal", "Damp"];
pub const HELLISH: u8 = 6;

/// How many alleles each chromosome has.
fn allele_count(c: usize) -> usize {
    match c {
        C_SPECIES => SPECIES.len(),
        C_SPEED => SPEED.len(),
        C_LIFESPAN => LIFESPAN.len(),
        C_FERTILITY => FERTILITY.len(),
        C_TEMPERATURE_TOLERANCE | C_HUMIDITY_TOLERANCE => TOLERANCE.len(),
        C_NOCTURNAL | C_TOLERANT_FLYER | C_CAVE_DWELLING => 2,
        C_FLOWER_PROVIDER => FLOWERS.len(),
        C_FLOWERING => FLOWERING.len(),
        C_TERRITORY => TERRITORY.len(),
        _ => EFFECTS.len(),
    }
}

/// Whether allele `a` of chromosome `c` is dominant (`EnumAllele`, the species' own flag). The
/// true and false alleles are both recessive, and so are the effects here (they do nothing).
pub fn dominant(c: usize, a: u8) -> bool {
    let a = usize::from(a);
    match c {
        C_SPECIES => SPECIES[a].dominant,
        C_SPEED => SPEED[a].2,
        C_LIFESPAN => LIFESPAN[a].2,
        C_FERTILITY => FERTILITY[a].2,
        C_TEMPERATURE_TOLERANCE | C_HUMIDITY_TOLERANCE => TOLERANCE[a].2,
        C_FLOWER_PROVIDER => FLOWERS[a].2,
        C_FLOWERING => FLOWERING[a].2,
        C_TERRITORY => TERRITORY[a].2,
        _ => false,
    }
}

/// A small xorshift generator: the game's randomness is not reachable from here.
pub struct Rng(u64);

impl Rng {
    pub fn new(seed: u64) -> Self {
        let mut r = Rng(seed ^ 0x9E37_79B9_7F4A_7C15);
        r.0 |= 1;
        r.next();
        r
    }

    pub fn next(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.0 = x;
        x.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }

    /// In 0..1, as `Random.nextFloat`.
    pub fn float(&mut self) -> f32 {
        (self.next() >> 40) as f32 / (1u64 << 24) as f32
    }

    /// In 0..n, as `Random.nextInt(n)`.
    pub fn below(&mut self, n: u32) -> u32 {
        (self.next() % u64::from(n.max(1))) as u32
    }

    pub fn coin(&mut self) -> bool {
        self.next() >> 63 == 1
    }
}

/// Each chromosome's primary and secondary allele.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Genome(pub [[u8; 2]; CHROMOSOMES]);

impl Genome {
    /// A pure-bred bee of species `i` (`templateAsGenome`).
    pub fn of_species(i: usize) -> Self {
        Genome(SPECIES[i].template.map(|a| [a, a]))
    }

    pub fn active(&self, c: usize) -> u8 {
        let [p, s] = self.0[c];
        if dominant(c, p) || !dominant(c, s) { p } else { s }
    }

    pub fn inactive(&self, c: usize) -> u8 {
        let [p, s] = self.0[c];
        if self.active(c) == p { s } else { p }
    }

    /// `getPrimary`: the active species.
    pub fn species(&self) -> &'static Species {
        &SPECIES[usize::from(self.active(C_SPECIES))]
    }

    /// `getSecondary`: the inactive species.
    pub fn secondary_species(&self) -> &'static Species {
        &SPECIES[usize::from(self.inactive(C_SPECIES))]
    }

    pub fn speed(&self) -> f32 {
        SPEED[usize::from(self.active(C_SPEED))].1
    }

    pub fn lifespan(&self) -> u32 {
        LIFESPAN[usize::from(self.active(C_LIFESPAN))].1
    }

    pub fn fertility(&self) -> u32 {
        FERTILITY[usize::from(self.active(C_FERTILITY))].1
    }

    pub fn flag(&self, c: usize) -> bool {
        self.active(c) == 1
    }

    pub fn flowers(&self) -> u8 {
        self.active(C_FLOWER_PROVIDER)
    }

    pub fn territory(&self) -> [i32; 3] {
        TERRITORY[usize::from(self.active(C_TERRITORY))].1
    }

    /// The 26 alleles as hex.
    pub fn encode(&self) -> String {
        self.0.iter().flatten().map(|a| format!("{a:02x}")).collect()
    }

    /// What [`encode`](Self::encode) wrote; none when any allele is out of its range.
    pub fn decode(text: &str) -> Option<Self> {
        if text.len() != CHROMOSOMES * 4 || !text.is_ascii() {
            return None;
        }
        let mut g = [[0u8; 2]; CHROMOSOMES];
        for (c, pair) in g.iter_mut().enumerate() {
            for (k, a) in pair.iter_mut().enumerate() {
                let at = (c * 2 + k) * 2;
                *a = u8::from_str_radix(&text[at..at + 2], 16).ok()?;
                if usize::from(*a) >= allele_count(c) {
                    return None;
                }
            }
        }
        Some(Genome(g))
    }

    /// Whether the two chromosomes of every kind are the same species pair: Forestry's "pure bred".
    pub fn pure(&self, c: usize) -> bool {
        self.0[c][0] == self.0[c][1]
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Drone,
    Princess,
    Queen,
}

impl Kind {
    pub fn item(self) -> &'static str {
        match self {
            Kind::Drone => "forestry:bee_drone",
            Kind::Princess => "forestry:bee_princess",
            Kind::Queen => "forestry:bee_queen",
        }
    }

    pub fn of_item(id: &str) -> Option<Self> {
        match id {
            "forestry:bee_drone" => Some(Kind::Drone),
            "forestry:bee_princess" => Some(Kind::Princess),
            "forestry:bee_queen" => Some(Kind::Queen),
            _ => None,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Kind::Drone => "Drone",
            Kind::Princess => "Princess",
            Kind::Queen => "Queen",
        }
    }

    pub fn max_stack(self) -> u32 {
        if self == Kind::Drone { 64 } else { 1 }
    }
}

/// A bee (`Bee`): its genome, a queen's mate, a queen's health, and whether its line is pristine.
#[derive(Clone, Debug, PartialEq)]
pub struct Bee {
    pub genome: Genome,
    pub mate: Option<Genome>,
    pub health: u32,
    pub max_health: u32,
    pub pristine: bool,
    pub generation: u32,
    pub analyzed: bool,
}

const K_GENOME: &str = "genome";
const K_MATE: &str = "mate";
const K_HEALTH: &str = "health";
const K_MAX_HEALTH: &str = "max_health";
const K_PRISTINE: &str = "pristine";
const K_GENERATION: &str = "generation";
const K_ANALYZED: &str = "analyzed";

fn key<K: From<&'static str>>(_: &std::collections::BTreeMap<K, Tag>, k: &'static str) -> K {
    k.into()
}

pub fn int(nbt: &Compound, k: &'static str) -> Option<i64> {
    match nbt.get(&key(nbt, k))? {
        Tag::Int(v) => Some(i64::from(*v)),
        Tag::Short(v) => Some(i64::from(*v)),
        Tag::Byte(v) => Some(i64::from(*v)),
        Tag::Long(v) => Some(*v),
        _ => None,
    }
}

fn string(nbt: &Compound, k: &'static str) -> Option<String> {
    match nbt.get(&key(nbt, k))? {
        Tag::String(s) => Some(s.to_string_lossy()),
        _ => None,
    }
}

impl Bee {
    /// A new bee: its health its lifespan, as Forestry's `Bee` begins.
    pub fn new(genome: Genome, pristine: bool, generation: u32) -> Self {
        let health = genome.lifespan();
        Bee { genome, mate: None, health, max_health: health, pristine, generation, analyzed: false }
    }

    pub fn of_species(i: usize) -> Self {
        Bee::new(Genome::of_species(i), true, 0)
    }

    pub fn to_nbt(&self) -> Compound {
        let mut c = Compound::new();
        c.insert(K_GENOME.into(), Tag::String(self.genome.encode().as_str().into()));
        if let Some(m) = &self.mate {
            c.insert(K_MATE.into(), Tag::String(m.encode().as_str().into()));
        }
        c.insert(K_HEALTH.into(), Tag::Int(self.health as i32));
        c.insert(K_MAX_HEALTH.into(), Tag::Int(self.max_health as i32));
        c.insert(K_PRISTINE.into(), Tag::Byte(i8::from(self.pristine)));
        c.insert(K_GENERATION.into(), Tag::Int(self.generation as i32));
        c.insert(K_ANALYZED.into(), Tag::Byte(i8::from(self.analyzed)));
        c
    }

    /// The SNBT a loot table's `set_components` gives `minecraft:custom_data`.
    pub fn to_snbt(&self) -> String {
        format!(
            "{{genome:\"{}\",health:{},max_health:{},pristine:{}b,generation:{},analyzed:{}b}}",
            self.genome.encode(),
            self.health,
            self.max_health,
            i8::from(self.pristine),
            self.generation,
            i8::from(self.analyzed)
        )
    }

    pub fn from_nbt(nbt: &Compound) -> Option<Self> {
        let genome = Genome::decode(&string(nbt, K_GENOME)?)?;
        let mate = string(nbt, K_MATE).and_then(|m| Genome::decode(&m));
        let max_health = int(nbt, K_MAX_HEALTH).map_or(genome.lifespan(), |v| v.clamp(1, 1000) as u32);
        let health = int(nbt, K_HEALTH).map_or(max_health, |v| v.clamp(0, i64::from(max_health)) as u32);
        Some(Bee {
            genome,
            mate,
            health,
            max_health,
            pristine: int(nbt, K_PRISTINE).is_none_or(|v| v != 0),
            generation: int(nbt, K_GENERATION).unwrap_or(0).clamp(0, 1_000_000) as u32,
            analyzed: int(nbt, K_ANALYZED).is_some_and(|v| v != 0),
        })
    }

    /// The name Forestry gives it: `Forest Drone`.
    pub fn display_name(&self, kind: Kind) -> String {
        format!("{} {}", self.genome.species().name, kind.name())
    }

    /// A princess mated with `drone`: now a queen.
    pub fn mated(&self, drone: &Genome) -> Bee {
        let mut queen = Bee::new(self.genome, self.pristine, self.generation);
        queen.mate = Some(*drone);
        queen.analyzed = self.analyzed;
        queen
    }

    /// `IndividualLiving.age`: a work cycle's aging, slower by `lifespan_modifier`.
    pub fn age(&mut self, lifespan_modifier: f32, rng: &mut Rng) {
        if lifespan_modifier <= 0.0 {
            return;
        }
        let mut multiplier = 1.0 / lifespan_modifier;
        while multiplier > 1.0 {
            self.health = self.health.saturating_sub(1);
            multiplier -= 1.0;
        }
        if multiplier > 0.0 && rng.float() < multiplier {
            self.health = self.health.saturating_sub(1);
        }
    }

    /// `Bee.produceStacks`: what a work cycle makes. The secondary species' products need a
    /// chance rounded from half theirs, as Forestry's do (so they come almost never).
    pub fn produce(&self, production: f32, jubilant: bool, rng: &mut Rng) -> Vec<&'static str> {
        let modifier = self.genome.speed() * production;
        let mut out = Vec::new();
        for (item, chance) in self.genome.species().products {
            if rng.float() < chance * modifier {
                out.push(*item);
            }
        }
        for (item, chance) in self.genome.secondary_species().products {
            if rng.float() < (chance / 2.0).round() * modifier {
                out.push(*item);
            }
        }
        if jubilant {
            for (item, chance) in self.genome.species().specialties {
                if rng.float() < chance * modifier {
                    out.push(*item);
                }
            }
        }
        out
    }

    /// A queen's children when she dies: a princess and her fertility in drones.
    pub fn offspring(&self, mutation: f32, env: &Env, rng: &mut Rng) -> Vec<(Kind, Bee)> {
        let mate = self.mate.unwrap_or(self.genome);
        let mut out = Vec::new();
        let child = |rng: &mut Rng| breed(&self.genome, &mate, mutation, env, rng);
        out.push((Kind::Princess, Bee::new(child(rng), self.pristine, self.generation + 1)));
        for _ in 0..self.genome.fertility() {
            out.push((Kind::Drone, Bee::new(child(rng), true, 0)));
        }
        out
    }
}

/// `Bee.createOffspring`: each parent may mutate, then each chromosome takes one allele of each.
pub fn breed(one: &Genome, two: &Genome, mutation: f32, env: &Env, rng: &mut Rng) -> Genome {
    let p1 = mutate(one, two, mutation, env, rng).map_or(one.0, |g| g.0);
    let p2 = mutate(two, one, mutation, env, rng).map_or(two.0, |g| g.0);
    let mut out = [[0u8; 2]; CHROMOSOMES];
    for c in 0..CHROMOSOMES {
        let a = p1[c][usize::from(!rng.coin())];
        let b = p2[c][usize::from(!rng.coin())];
        out[c] = if rng.coin() { [a, b] } else { [b, a] };
    }
    Genome(out)
}

/// `BeeRoot.mutateSpecies`: one parent's primary species and the other's secondary, in random
/// order, tried against each mutation (shuffled); the first that rolls gives its species' template.
pub fn mutate(one: &Genome, two: &Genome, modifier: f32, env: &Env, rng: &mut Rng) -> Option<Genome> {
    let (a0, a1) = if rng.coin() {
        (one.0[C_SPECIES][0], two.0[C_SPECIES][1])
    } else {
        (two.0[C_SPECIES][0], one.0[C_SPECIES][1])
    };
    let (a0, a1) = (usize::from(a0), usize::from(a1));
    let mut order: Vec<usize> = (0..MUTATIONS.len()).collect();
    for i in (1..order.len()).rev() {
        order.swap(i, rng.below(i as u32 + 1) as usize);
    }
    for i in order {
        let m = &MUTATIONS[i];
        if !((m.a == a0 && m.b == a1) || (m.a == a1 && m.b == a0)) || !restriction_met(m.restrict, env) {
            continue;
        }
        let chance = m.chance as f32 * modifier;
        if chance > rng.float() * 100.0 {
            return Some(Genome::of_species(m.result));
        }
    }
    None
}

fn restriction_met(r: Restrict, env: &Env) -> bool {
    match r {
        Restrict::None => true,
        Restrict::Biome("nether") => env.nether,
        Restrict::Biome("forest") => env.forest,
        Restrict::Biome("plains") => env.plains,
        Restrict::Biome(_) => false,
        Restrict::Climate(lo, hi, hum) => (lo..=hi).contains(&env.temperature) && (hum < 0 || env.humidity == hum as u8),
        Restrict::Date(m1, d1, m2, d2) => {
            let (m, d) = env.date;
            let now = m * 100 + d;
            let (from, to) = (m1 * 100 + d1, m2 * 100 + d2);
            if from <= to { (from..=to).contains(&now) } else { now >= from || now <= to }
        }
    }
}

/// Where a housing stands, as the server last saw it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Env {
    pub temperature: u8,
    pub humidity: u8,
    pub day: bool,
    pub raining: bool,
    pub sky: bool,
    /// The flower provider and territory the flowers were looked for with, and whether any were.
    pub flowers: Option<(u8, u8, bool)>,
    /// No other creature in the territory, for the hermits.
    pub alone: bool,
    pub nether: bool,
    pub forest: bool,
    pub plains: bool,
    /// Month and day.
    pub date: (u32, u32),
}

/// Forestry's `EnumTemperature.getFromValue` of a biome's temperature; the Nether is hellish.
pub fn temperature_of(value: f32, nether: bool) -> u8 {
    if nether {
        HELLISH
    } else if value > 1.0 {
        5
    } else if value > 0.85 {
        4
    } else if value > 0.35 {
        3
    } else if value > 0.0 {
        2
    } else {
        1
    }
}

/// `EnumHumidity.getFromValue` of a biome's downfall.
pub fn humidity_of(value: f32) -> u8 {
    if value > 0.85 {
        2
    } else if value >= 0.3 {
        1
    } else {
        0
    }
}

/// The range tolerance allele `t` gives about `base`.
pub fn tolerated(base: u8, t: u8) -> (u8, u8) {
    let t = usize::from(t);
    let n = TOLERANCE[t].1;
    match t {
        0 => (base, base),
        1..=5 => (base.saturating_sub(n), base + n),
        6..=10 => (base, base + n),
        _ => (base.saturating_sub(n), base),
    }
}

/// Why a housing is not working (its screen's error), or that it is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status {
    Working = 0,
    NoQueen = 1,
    NoDrone = 2,
    NotDay = 3,
    Raining = 4,
    NoSky = 5,
    TooHot = 6,
    TooCold = 7,
    TooHumid = 8,
    TooArid = 9,
    NoFlowers = 10,
    NoSpace = 11,
    Waiting = 12,
    Breeding = 13,
}

impl Status {
    pub fn from_code(code: i32) -> Self {
        use Status::*;
        [Working, NoQueen, NoDrone, NotDay, Raining, NoSky, TooHot, TooCold, TooHumid, TooArid, NoFlowers, NoSpace, Waiting, Breeding]
            .get(code.max(0) as usize)
            .copied()
            .unwrap_or(Working)
    }

    /// Forestry's own words (`for.errors.*.desc`).
    pub fn text(self) -> &'static str {
        match self {
            Status::Working => "Working",
            Status::NoQueen => "No queen",
            Status::NoDrone => "No drone",
            Status::NotDay => "Not daytime",
            Status::Raining => "Rain",
            Status::NoSky => "Sky obstructed",
            Status::TooHot => "Too Hot",
            Status::TooCold => "Too Cold",
            Status::TooHumid => "Too Humid",
            Status::TooArid => "Too Dry",
            Status::NoFlowers => "No flowers",
            Status::NoSpace => "No inventory space",
            Status::Waiting => "Looking around",
            Status::Breeding => "Breeding",
        }
    }
}

/// `BeekeepingLogic.canWork` for a queen: the first thing stopping her, if any.
pub fn can_work(genome: &Genome, env: &Env) -> Option<Status> {
    let species = genome.species();
    if !env.day && !genome.flag(C_NOCTURNAL) {
        return Some(Status::NotDay);
    }
    if env.raining && !genome.flag(C_TOLERANT_FLYER) {
        return Some(Status::Raining);
    }
    if !env.sky && !genome.flag(C_CAVE_DWELLING) {
        return Some(Status::NoSky);
    }
    let (lo, hi) = tolerated(species.temperature, genome.active(C_TEMPERATURE_TOLERANCE));
    if env.temperature > hi {
        return Some(Status::TooHot);
    }
    if env.temperature < lo {
        return Some(Status::TooCold);
    }
    let (lo, hi) = tolerated(species.humidity, genome.active(C_HUMIDITY_TOLERANCE));
    if env.humidity > hi {
        return Some(Status::TooHumid);
    }
    if env.humidity < lo {
        return Some(Status::TooArid);
    }
    match env.flowers {
        Some((f, t, found)) if f == genome.flowers() && t == genome.active(C_TERRITORY) => (!found).then_some(Status::NoFlowers),
        _ => Some(Status::Waiting),
    }
}

/// The housing's modifiers (`BeeHousingModifier`): each multiplies in, told the product so far.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Modifiers {
    pub production: f32,
    pub mutation: f32,
    pub lifespan: f32,
}

/// The Apiary's (production 0.1) or the Bee House's (production 0.25, no mutations, three times
/// the lifespan), and each Untreated Frame doubling production while it is under 10.
pub fn modifiers(bee_house: bool, frames: usize) -> Modifiers {
    let mut m = if bee_house {
        Modifiers { production: 0.25, mutation: 0.0, lifespan: 3.0 }
    } else {
        Modifiers { production: 0.1, mutation: 1.0, lifespan: 1.0 }
    };
    for _ in 0..frames {
        m.production *= if m.production < 10.0 { 2.0 } else { 1.0 };
    }
    m
}

/// A work cycle: `BeekeepingLogic`'s queen work cycle throttle.
pub const WORK_CYCLE: u32 = 550;
/// Ticks a princess and a drone take to become a queen.
pub const BREEDING: u32 = 100;

/// Whether the queen's species is happy, for her specialties: both her species must be.
pub fn jubilant(genome: &Genome, env: &Env) -> bool {
    let ok = |s: &Species| !s.hermit || env.alone;
    ok(genome.species()) && ok(genome.secondary_species())
}

/// Today's month and day (UTC), for the festive mutations.
pub fn today() -> (u32, u32) {
    let days = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() / 86_400) as i64;
    let (_, m, d) = civil(days);
    (m, d)
}

/// Days since 1970-01-01 as year, month, day (Howard Hinnant's algorithm).
pub fn civil(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (yoe + era * 400 + i64::from(m <= 2), m, d)
}

/// The index of species `uid`.
pub fn species_index(uid: &str) -> Option<usize> {
    SPECIES.iter().position(|s| s.uid == uid)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(uid: &str) -> usize {
        species_index(uid).unwrap()
    }

    fn fair() -> Env {
        Env {
            temperature: 3,
            humidity: 1,
            day: true,
            sky: true,
            alone: true,
            flowers: Some((0, 0, true)),
            date: (6, 1),
            ..Env::default()
        }
    }

    #[test]
    fn the_tables_are_forestrys() {
        assert_eq!(SPECIES.len(), 44);
        let forest = Genome::of_species(s("forest"));
        // The default template, with the Forest bee's fertility and flowering.
        assert_eq!(forest.speed(), 0.3);
        assert_eq!(forest.lifespan(), 20);
        assert_eq!(forest.fertility(), 3);
        assert_eq!(forest.territory(), [9, 6, 9]);
        assert!(!forest.flag(C_NOCTURNAL));
        let steadfast = Genome::of_species(s("steadfast"));
        assert!(steadfast.flag(C_NOCTURNAL) && steadfast.flag(C_CAVE_DWELLING));
        assert_eq!(SPECIES[s("ended")].name, "Ender");
        assert_eq!(SPECIES[s("modest")].temperature, 5);
        assert!(SPECIES[s("monastic")].hermit);
        // Every species' template names itself.
        for (i, sp) in SPECIES.iter().enumerate() {
            assert_eq!(usize::from(sp.template[C_SPECIES]), i, "{}", sp.uid);
        }
        for m in &MUTATIONS {
            assert!(m.a < SPECIES.len() && m.b < SPECIES.len() && m.result < SPECIES.len());
        }
    }

    #[test]
    fn dominant_alleles_are_active() {
        let mut g = Genome::of_species(s("forest"));
        // Forest (dominant) over Modest (recessive), either way round.
        g.0[C_SPECIES] = [s("modest") as u8, s("forest") as u8];
        assert_eq!(g.species().uid, "forest");
        assert_eq!(g.secondary_species().uid, "modest");
        g.0[C_SPECIES] = [s("modest") as u8, s("tropical") as u8];
        assert_eq!(g.species().uid, "modest");
        // Slowest (dominant) beats Fastest.
        g.0[C_SPEED] = [6, 0];
        assert_eq!(g.speed(), 0.3);
    }

    #[test]
    fn a_bee_survives_its_nbt_and_bad_genomes_are_refused() {
        let mut bee = Bee::of_species(s("imperial"));
        bee.mate = Some(Genome::of_species(s("noble")));
        bee.health = 7;
        bee.pristine = false;
        bee.generation = 3;
        bee.analyzed = true;
        assert_eq!(Bee::from_nbt(&bee.to_nbt()), Some(bee.clone()));
        assert_eq!(Genome::decode(&bee.genome.encode()), Some(bee.genome));
        assert!(Genome::decode("zz").is_none());
        let mut bad = bee.genome.encode();
        bad.replace_range(0..2, "ff");
        assert!(Genome::decode(&bad).is_none());
        assert!(bee.to_snbt().contains(&bee.genome.encode()));
    }

    #[test]
    fn housings_modify_as_forestrys() {
        assert_eq!(modifiers(false, 0).production, 0.1);
        assert!((modifiers(false, 3).production - 0.8).abs() < 1e-6);
        let house = modifiers(true, 0);
        assert_eq!((house.production, house.mutation, house.lifespan), (0.25, 0.0, 3.0));
    }

    #[test]
    fn queens_age_by_the_lifespan_modifier() {
        let mut rng = Rng::new(1);
        let mut queen = Bee::of_species(s("forest"));
        queen.age(1.0, &mut rng);
        assert_eq!(queen.health, 19);
        // In a bee house a third of the cycles age her.
        let mut aged = 0;
        for _ in 0..3000 {
            let mut q = Bee::of_species(s("forest"));
            q.age(3.0, &mut rng);
            aged += 20 - q.health;
        }
        assert!((800..1200).contains(&aged), "{aged}");
    }

    #[test]
    fn climate_and_conditions_stop_a_queen() {
        let forest = Genome::of_species(s("forest"));
        assert_eq!(can_work(&forest, &fair()), None);
        assert_eq!(can_work(&forest, &Env { day: false, ..fair() }), Some(Status::NotDay));
        assert_eq!(can_work(&forest, &Env { raining: true, ..fair() }), Some(Status::Raining));
        assert_eq!(can_work(&forest, &Env { sky: false, ..fair() }), Some(Status::NoSky));
        assert_eq!(can_work(&forest, &Env { temperature: 5, ..fair() }), Some(Status::TooHot));
        assert_eq!(can_work(&forest, &Env { humidity: 0, ..fair() }), Some(Status::TooArid));
        assert_eq!(can_work(&forest, &Env { flowers: Some((0, 0, false)), ..fair() }), Some(Status::NoFlowers));
        assert_eq!(can_work(&forest, &Env { flowers: Some((3, 0, true)), ..fair() }), Some(Status::Waiting));
        // A Steadfast bee works at night underground.
        let steadfast = Genome::of_species(s("steadfast"));
        assert_eq!(can_work(&steadfast, &Env { day: false, sky: false, ..fair() }), None);
        // A Modest bee (hot, arid, tolerating both by one in temperature, down one in humidity)
        // works in a desert, not in a normal biome's humidity... which it tolerates down to arid.
        let modest = Genome::of_species(s("modest"));
        let desert = Env { temperature: 5, humidity: 0, flowers: Some((2, 0, true)), ..fair() };
        assert_eq!(can_work(&modest, &desert), None);
        assert_eq!(can_work(&modest, &Env { temperature: 3, ..desert.clone() }), Some(Status::TooCold));
        assert_eq!(temperature_of(2.0, false), 5);
        assert_eq!(temperature_of(0.8, false), 3);
        assert_eq!(temperature_of(0.0, false), 1);
        assert_eq!(temperature_of(0.5, true), HELLISH);
        assert_eq!((humidity_of(0.9), humidity_of(0.4), humidity_of(0.0)), (2, 1, 0));
    }

    #[test]
    fn two_hive_bees_mutate_into_common_and_never_in_a_bee_house() {
        let mut rng = Rng::new(7);
        let (forest, meadows) = (Genome::of_species(s("forest")), Genome::of_species(s("meadows")));
        let mut common = 0;
        let n = 4000;
        for _ in 0..n {
            if mutate(&forest, &meadows, 1.0, &fair(), &mut rng).is_some_and(|g| g.species().uid == "common") {
                common += 1;
            }
        }
        // 15 percent.
        assert!((n * 12 / 100..n * 18 / 100).contains(&common), "{common}");
        for _ in 0..500 {
            assert!(mutate(&forest, &meadows, 0.0, &fair(), &mut rng).is_none());
        }
    }

    #[test]
    fn restricted_mutations_need_their_place_and_time() {
        let mut rng = Rng::new(9);
        let (cultivated, modest) = (Genome::of_species(s("cultivated")), Genome::of_species(s("modest")));
        let sinister = |env: &Env, rng: &mut Rng| {
            (0..400).any(|_| mutate(&cultivated, &modest, 1.0, env, rng).is_some_and(|g| g.species().uid == "sinister"))
        };
        assert!(!sinister(&fair(), &mut rng));
        assert!(sinister(&Env { nether: true, ..fair() }, &mut rng));
        let (forest, meadows) = (Genome::of_species(s("forest")), Genome::of_species(s("meadows")));
        let leporine = |env: &Env, rng: &mut Rng| {
            (0..400).any(|_| mutate(&forest, &meadows, 1.0, env, rng).is_some_and(|g| g.species().uid == "leporine"))
        };
        assert!(!leporine(&fair(), &mut rng));
        assert!(leporine(&Env { date: (4, 2), ..fair() }, &mut rng));
        // Tipsy's range runs over the new year.
        assert!(restriction_met(Restrict::Date(12, 27, 1, 2), &Env { date: (1, 1), ..fair() }));
        assert!(!restriction_met(Restrict::Date(12, 27, 1, 2), &Env { date: (6, 1), ..fair() }));
    }

    #[test]
    fn a_queen_leaves_a_princess_and_her_fertility_in_drones() {
        let mut rng = Rng::new(3);
        let princess = Bee::of_species(s("forest"));
        let queen = princess.mated(&Genome::of_species(s("forest")));
        let kids = queen.offspring(1.0, &fair(), &mut rng);
        assert_eq!(kids.len(), 4);
        assert_eq!(kids.iter().filter(|(k, _)| *k == Kind::Princess).count(), 1);
        assert_eq!(kids[0].1.generation, 1);
        // Pure Forest parents breed Forest bees (Forest has no mutation with itself).
        assert!(kids.iter().all(|(_, b)| b.genome == Genome::of_species(s("forest"))));
    }

    #[test]
    fn production_follows_speed_and_housing() {
        let mut rng = Rng::new(5);
        let queen = Bee::of_species(s("forest"));
        let n = 20_000;
        let made: usize = (0..n).map(|_| queen.produce(1.0, true, &mut rng).len()).sum();
        // 0.3 chance at speed 0.3.
        assert!((n * 7 / 100..n * 11 / 100).contains(&made), "{made}");
        // Austere's powdery comb is a specialty: only while jubilant.
        let austere = Bee::of_species(s("austere"));
        assert!((0..2000).all(|_| !austere.produce(1.0, false, &mut rng).contains(&"forestry:powdery_comb")));
        assert!((0..2000).any(|_| austere.produce(1.0, true, &mut rng).contains(&"forestry:powdery_comb")));
    }

    #[test]
    fn the_calendar_is_right() {
        assert_eq!(civil(0), (1970, 1, 1));
        assert_eq!(civil(20_454), (2026, 1, 1));
        assert_eq!(civil(20_788), (2026, 12, 1));
    }
}
