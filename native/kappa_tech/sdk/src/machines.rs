//! The Kappa machines, apart from the game, so they can be tested: what each machine holds and
//! what a second of work does. Their power (FE) leaves and arrives through the game's energy
//! (Kappa Cells, Kappa pipes and other mods' blocks): see `cell.rs` and `pipes.rs`.
//!
//! - Kappa Extractor: takes Jars of Fairy and Gensokyo Blooms, and after a few seconds gives back
//!   Fairy Milk and an empty Fairy Jar, or Bloom Nectar. It needs no power.
//! - Kappa Boiler: boils Fairy Milk and Bloom Nectar into steam and a little power. Each needs
//!   heat to start. A burning furnace joined to it by a gas pipe heats it for nothing; lava
//!   buckets and fire charges heat it too; and with none of those it heats with power (FE),
//!   which costs more than boiling gives back. A Fairy Jar set on top is milked straight into it.
//! - Kappa Cell: holds 6,400,000 FE, as Mekanism's Advanced Energy Cube (`cell.rs`).
//! - Doll Charger: spends power while Alice's dolls are near it; Alice Dolls heals them there and
//!   their love grows.

pub const NS: &str = "kappa_tech";
pub const EXTRACTOR: &str = "kappa_tech:kappa_extractor";
pub const BOILER: &str = "kappa_tech:kappa_boiler";
pub const CELL: &str = "kappa_tech:kappa_cell";
pub const UPGRADED_CELL: &str = "kappa_tech:upgraded_kappa_cell";
pub const GIGA_CELL: &str = "kappa_tech:giga_kappa_cell";
/// Creative only: a Giga Kappa Cell that comes full, and one that never runs out.
pub const CREATIVE_CELL: &str = "kappa_tech:creative_kappa_cell";
pub const INFINITE_CELL: &str = "kappa_tech:infinite_kappa_cell";
pub const SOLAR: &str = "kappa_tech:solar_generator";
pub const WIND: &str = "kappa_tech:wind_generator";
pub const GIGA_ALLOY: &str = "kappa_tech:giga_kappa_alloy";
pub const ENERGY_PIPE: &str = "kappa_tech:kappa_energy_pipe";
pub const ITEM_PIPE: &str = "kappa_tech:kappa_item_pipe";
pub const GAS_PIPE: &str = "kappa_tech:kappa_gas_pipe";
pub const WRENCH: &str = "kappa_tech:kappa_wrench";
/// Nitori's (`wrench.rs`): does all the wrench does, and more.
pub const UPGRADED_WRENCH: &str = "kappa_tech:upgraded_kappa_wrench";

pub fn is_wrench(id: &str) -> bool {
    id == WRENCH || id == UPGRADED_WRENCH
}

pub const CHARGER: &str = "kappa_tech:doll_charger";
pub const TURBINE: &str = "kappa_tech:moisture_turbine";

pub const FAIRY_JAR: &str = "kappa_tech:fairy_jar";
pub const JAR_OF_FAIRY: &str = "kappa_tech:jar_of_fairy";
pub const BLOOM: &str = "kappa_tech:gensokyo_bloom";
pub const FAIRY_MILK: &str = "kappa_tech:fairy_milk";
pub const NECTAR: &str = "kappa_tech:bloom_nectar";

pub const LAVA_BUCKET: &str = "minecraft:lava_bucket";
pub const FIRE_CHARGE: &str = "minecraft:fire_charge";

/// What the extractor makes of an item, and how many seconds it takes. A jar of fairies (a jar
/// code, see [`crate::fairies::jar_code`]) gives Fairy Milk by its fairies' rarity and how many
/// it holds, and comes back with them still in it.
pub fn extract(item: &str) -> Option<(Vec<String>, u32)> {
    if let Some((fairy, count)) = crate::fairies::parse_jar(item) {
        let (milk, secs) = crate::fairies::milking(fairy, count);
        let mut out = vec![FAIRY_MILK.to_owned(); milk as usize];
        out.push(crate::fairies::with_calm(crate::fairies::jar_code(fairy, count), crate::fairies::calm_of(item)));
        return Some((out, secs));
    }
    match item {
        BLOOM => Some((vec![NECTAR.to_owned()], 8)),
        _ => None,
    }
}

/// What boiling one extract takes and gives: the heat it needs to start, then the power and steam
/// each second, for `secs` seconds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Boil {
    pub heat: u32,
    pub fe: u32,
    pub steam: u32,
    pub secs: u32,
}

pub fn boil(item: &str) -> Option<Boil> {
    match item {
        // 150 FE and 700 mB of steam over 5 seconds, for 100 heat (400 FE heated with power).
        FAIRY_MILK => Some(Boil { heat: 100, fe: 30, steam: 140, secs: 5 }),
        // The rare flower's: no steam, but 6,000 FE over 10 seconds for 500 heat, three times
        // the 2,000 FE heating it with power costs.
        NECTAR => Some(Boil { heat: 500, fe: 600, steam: 0, secs: 10 }),
        _ => None,
    }
}

/// The heat a fuel gives the boiler.
pub fn heat_of(item: &str) -> Option<u32> {
    match item {
        LAVA_BUCKET => Some(1000),
        FIRE_CHARGE => Some(250),
        _ => None,
    }
}

/// What one heat costs a boiler heating with power.
pub const FE_PER_HEAT: u32 = 4;
/// The most heat a boiler makes with power in a second.
pub const FE_HEAT_RATE: u32 = 25;
/// The heat each burning furnace on a boiler's gas pipes gives it a second (shared between the
/// boilers on those pipes).
pub const FURNACE_HEAT: u32 = 10;
/// The most steam a boiler holds, in millibuckets; more vents.
pub const STEAM_MAX: u32 = 16_000;
/// The most steam a Moisture Turbine holds, in millibuckets.
pub const TURBINE_STEAM_MAX: u32 = 8_000;
/// The most steam a turbine turns in a second.
pub const TURBINE_RATE: u32 = 400;
/// The power 100 mB of steam turns into.
pub const FE_PER_100_STEAM: u32 = 40;
/// The power each side of a turbine in water gives a second, with or without steam.
pub const WATER_FE: u32 = 10;
/// The most heat a boiler keeps.
pub const HEAT_MAX: u32 = 10_000;
/// The most items waiting in a machine.
pub const QUEUE_MAX: usize = 16;
/// The power a charger spends each second for each doll near it.
pub const CHARGE_PER_DOLL: u32 = 5;
/// How near (in blocks, each way) a doll has to be to a charger.
pub const CHARGER_RANGE: f64 = 8.0;
/// A Solar Generator's power a tick in full sun: slow, but ten times a turbine side's in water.
pub const SOLAR_FE: u32 = 5;
/// A Wind Generator's power a tick at [`WIND_LOW_Y`] and below, and at [`WIND_HIGH_Y`] and above:
/// slow low down, and four times a solar's at the top.
pub const WIND_FE: (u32, u32) = (4, 16);
/// What each other turbine in water joined to one in water (side by side, in any shape: a 4x4, a
/// 1x16) adds to its water's power, in percent.
pub const CROWD_BONUS: u32 = 7;
pub const WIND_LOW_Y: i32 = 24;
pub const WIND_HIGH_Y: i32 = 255;
/// The blocks above a Wind Generator that must be open air for its blades, as Mekanism's tower.
pub const WIND_CLEARANCE: i32 = 4;

/// What a Solar Generator makes a second: full in sun, a fifth in rain, nothing at night or
/// under a roof (Mekanism's rule).
pub fn solar_second(day: bool, sky: bool, rain: bool) -> u32 {
    match (day && sky, rain) {
        (false, _) => 0,
        (true, false) => SOLAR_FE * 20,
        (true, true) => SOLAR_FE * 20 / 5,
    }
}

/// What a turbine's `water` sides make a second, with `crowd` turbines in water joined together.
pub fn water_power(water: u32, crowd: u32) -> u32 {
    water * WATER_FE * (100 + CROWD_BONUS * crowd.saturating_sub(1)) / 100
}

/// Turbines that touch, side by side, in groups: each one's group's size (its own place in
/// `at`, the same order out).
pub fn crowds(at: &[[i32; 3]]) -> Vec<u32> {
    let mut group = vec![usize::MAX; at.len()];
    let mut sizes = Vec::new();
    for start in 0..at.len() {
        if group[start] != usize::MAX {
            continue;
        }
        let g = sizes.len();
        let mut todo = vec![start];
        group[start] = g;
        let mut n = 0;
        while let Some(i) = todo.pop() {
            n += 1;
            for j in 0..at.len() {
                let d: i32 = (0..3).map(|k| (at[i][k] - at[j][k]).abs()).sum();
                if group[j] == usize::MAX && d == 1 {
                    group[j] = g;
                    todo.push(j);
                }
            }
        }
        sizes.push(n);
    }
    group.into_iter().map(|g| sizes[g]).collect()
}

/// What a Wind Generator at height `y` makes a tick: more the higher it stands.
pub fn wind_tick(y: i32) -> u32 {
    let (lo, hi) = WIND_FE;
    let y = y.clamp(WIND_LOW_Y, WIND_HIGH_Y) - WIND_LOW_Y;
    lo + (hi - lo) * y as u32 / (WIND_HIGH_Y - WIND_LOW_Y) as u32
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Kind {
    Extractor,
    Boiler,
    Charger,
    Turbine,
    Solar,
    Wind,
}

impl Kind {
    pub fn of_block(block: &str) -> Option<Self> {
        Some(match block {
            EXTRACTOR => Self::Extractor,
            BOILER => Self::Boiler,
            CHARGER => Self::Charger,
            TURBINE => Self::Turbine,
            SOLAR => Self::Solar,
            WIND => Self::Wind,
            _ => return None,
        })
    }

    pub fn block(self) -> &'static str {
        match self {
            Self::Extractor => EXTRACTOR,
            Self::Boiler => BOILER,
            Self::Charger => CHARGER,
            Self::Turbine => TURBINE,
            Self::Solar => SOLAR,
            Self::Wind => WIND,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Extractor => "Kappa Extractor",
            Self::Boiler => "Kappa Boiler",
            Self::Charger => "Doll Charger",
            Self::Turbine => "Moisture Turbine",
            Self::Solar => "Solar Generator",
            Self::Wind => "Wind Generator",
        }
    }

    /// The most power it holds.
    pub fn capacity(self) -> u32 {
        match self {
            Self::Extractor => 0,
            Self::Boiler => 20_000,
            Self::Charger => 5_000,
            Self::Turbine => 20_000,
            // Mekanism's: 96,000 J and 200,000 J.
            Self::Solar => 38_400,
            Self::Wind => 80_000,
        }
    }

    /// Whether it makes power for its neighbours and pipes to take.
    pub fn makes_power(self) -> bool {
        matches!(self, Self::Boiler | Self::Turbine | Self::Solar | Self::Wind)
    }

    fn code(self) -> &'static str {
        match self {
            Self::Extractor => "E",
            Self::Boiler => "H",
            Self::Charger => "C",
            Self::Turbine => "T",
            Self::Solar => "S",
            Self::Wind => "W",
        }
    }

    fn from_code(code: &str) -> Option<Self> {
        Some(match code {
            "E" => Self::Extractor,
            "H" => Self::Boiler,
            "T" => Self::Turbine,
            "C" => Self::Charger,
            "S" => Self::Solar,
            "W" => Self::Wind,
            _ => return None,
        })
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Machine {
    pub kind: Kind,
    pub dimension: String,
    pub pos: [i32; 3],
    pub power: u32,
    pub heat: u32,
    /// What waits to be extracted or heated, first first.
    pub queue: Vec<String>,
    /// What it works on now, and the seconds left.
    pub working: Option<(String, u32)>,
    /// The dolls the charger looked after in its last second.
    pub charging: u32,
    /// The power a boiler has made, for its neighbours and pipes to take (`power` is what it
    /// heats with).
    pub made: u32,
    /// A boiler's steam, in millibuckets; a Doll Charger's PE, taken from hearts (`pe_apple.rs`).
    pub steam: u32,
    /// The heat a boiler's furnaces give it this second; the game sets it before each second.
    pub warmth: u32,
    /// The sides of a turbine in water this second; the game sets it before each second.
    pub water: u32,
    /// The power a generator makes this second; the game sets it before each second.
    pub gain: u32,
    /// What a generator made last second, for its status.
    pub gain_shown: u32,
    /// How many turbines in water this one is joined with, itself counted; the game sets it
    /// before each second.
    pub crowd: u32,
}

impl Machine {
    pub fn new(kind: Kind, dimension: &str, pos: [i32; 3]) -> Self {
        Self { kind, dimension: dimension.to_owned(), pos, power: 0, heat: 0, queue: Vec::new(), working: None, charging: 0, made: 0, steam: 0, warmth: 0, water: 0, gain: 0, gain_shown: 0, crowd: 1 }
    }

    /// Whether it takes `item` from a player's hand.
    pub fn accepts(&self, item: &str) -> bool {
        match self.kind {
            Kind::Extractor => extract(item).is_some() && self.queue.len() < QUEUE_MAX,
            Kind::Boiler => {
                (boil(item).is_some() && self.queue.len() < QUEUE_MAX)
                    || heat_of(item).is_some_and(|h| self.heat + h <= HEAT_MAX)
            }
            _ => false,
        }
    }

    /// Takes `item` (see [`Machine::accepts`]): a fuel is heat at once, the rest waits.
    pub fn insert(&mut self, item: &str) -> bool {
        if !self.accepts(item) {
            return false;
        }
        match heat_of(item) {
            Some(h) if self.kind == Kind::Boiler => self.heat += h,
            _ => self.queue.push(item.to_owned()),
        }
        true
    }

    /// A second of work: what an extractor has finished (to drop), nothing for the others.
    pub fn second(&mut self) -> Vec<String> {
        match self.kind {
            Kind::Extractor => self.extractor_second(),
            Kind::Boiler => {
                self.boiler_second();
                Vec::new()
            }
            Kind::Turbine => {
                self.turbine_second();
                Vec::new()
            }
            Kind::Charger => Vec::new(),
            Kind::Solar | Kind::Wind => {
                self.gain_shown = std::mem::take(&mut self.gain);
                self.made = (self.made + self.gain_shown).min(self.kind.capacity());
                Vec::new()
            }
        }
    }

    fn extractor_second(&mut self) -> Vec<String> {
        if self.working.is_none() && !self.queue.is_empty() {
            let item = self.queue.remove(0);
            let secs = extract(&item).map_or(1, |(_, s)| s);
            self.working = Some((item, secs));
        }
        let Some((item, left)) = &mut self.working else { return Vec::new() };
        *left = left.saturating_sub(1);
        if *left > 0 {
            return Vec::new();
        }
        let mut out = extract(item).map_or_else(Vec::new, |(o, _)| o);
        // Now and then a fairy is milked dry: the jar comes back with one less, or empty.
        if let Some((fairy, count)) = crate::fairies::parse_jar(item) {
            out.pop();
            out.push(match crate::fairies::after_milking(count, crate::fairies::roll()) {
                0 => FAIRY_JAR.to_owned(),
                left => crate::fairies::with_calm(crate::fairies::jar_code(fairy, left), crate::fairies::calm_of(item).min(left)),
            });
        }
        self.working = None;
        out
    }

    fn boiler_second(&mut self) {
        let cap = self.kind.capacity();
        self.heat = (self.heat + std::mem::take(&mut self.warmth)).min(HEAT_MAX);
        if self.working.is_none()
            && let Some(b) = self.queue.first().and_then(|i| boil(i))
        {
            if self.heat < b.heat {
                // Heating with power: FE_PER_HEAT a heat, FE_HEAT_RATE heat a second at most.
                let h = (b.heat - self.heat).min(FE_HEAT_RATE).min(self.power / FE_PER_HEAT);
                self.power -= h * FE_PER_HEAT;
                self.heat += h;
            }
            if self.heat >= b.heat {
                self.heat -= b.heat;
                let item = self.queue.remove(0);
                self.working = Some((item, b.secs));
            }
        }
        let Some((item, left)) = &mut self.working else { return };
        let Some(b) = boil(item) else {
            self.working = None;
            return;
        };
        // A boiler full of power waits, keeping its extract hot.
        if self.made + b.fe > cap {
            return;
        }
        self.made += b.fe;
        self.steam = (self.steam + b.steam).min(STEAM_MAX);
        *left = left.saturating_sub(1);
        if *left == 0 {
            self.working = None;
        }
    }

    /// A turbine's second: a little power from each side in water, and power from its steam.
    fn turbine_second(&mut self) {
        let cap = self.kind.capacity();
        let water = std::mem::take(&mut self.water).min(6);
        let crowd = std::mem::replace(&mut self.crowd, 1).max(1);
        self.made = (self.made + water_power(water, crowd)).min(cap);
        let fit = (cap - self.made) * 100 / FE_PER_100_STEAM;
        let used = self.steam.min(TURBINE_RATE).min(fit);
        self.steam -= used;
        self.made += used * FE_PER_100_STEAM / 100;
    }

    /// The steam a turbine has room for.
    pub fn steam_room(&self) -> u32 {
        if self.kind == Kind::Turbine { TURBINE_STEAM_MAX.saturating_sub(self.steam) } else { 0 }
    }

    /// The power it has for a neighbour or a pipe: what a boiler or a turbine has made.
    pub fn spare(&self) -> u32 {
        if self.kind.makes_power() { self.made } else { 0 }
    }

    /// Gives up to `max` of its [`Machine::spare`] power: how much.
    pub fn give(&mut self, max: u32) -> u32 {
        let n = self.spare().min(max);
        self.made -= n;
        n
    }

    /// The power it takes in: a charger's room, and a boiler's for heating with.
    pub fn room(&self) -> u32 {
        match self.kind {
            Kind::Charger | Kind::Boiler => self.kind.capacity().saturating_sub(self.power),
            Kind::Extractor | Kind::Turbine | Kind::Solar | Kind::Wind => 0,
        }
    }

    /// Takes in up to `amount` (see [`Machine::room`]): how much it took.
    pub fn take(&mut self, amount: u32) -> u32 {
        let n = self.room().min(amount);
        self.power += n;
        n
    }

    pub fn is_working(&self) -> bool {
        self.working.is_some()
    }

    /// What a right-click with an empty hand shows.
    pub fn status(&self) -> String {
        let name = self.kind.name();
        match self.kind {
            Kind::Extractor => {
                let now = self.working.as_ref().map_or_else(|| "idle".to_owned(), |(i, s)| format!("{} ({s}s)", item_name(i)));
                format!("{name}: {now}, {} waiting", self.queue.len())
            }
            Kind::Boiler => {
                let now = self.working.as_ref().map_or_else(|| "cold".to_owned(), |(i, _)| format!("boiling {}", item_name(i)));
                format!(
                    "{name}: {now}, heat {}, steam {} / {} mB, {} waiting; made {} FE, {} FE to heat with",
                    self.heat,
                    fe(self.steam),
                    fe(STEAM_MAX),
                    self.queue.len(),
                    fe(self.made),
                    fe(self.power)
                )
            }
            Kind::Turbine => format!(
                "{name}: steam {} / {} mB, {} FE made / {}{}",
                fe(self.steam),
                fe(TURBINE_STEAM_MAX),
                fe(self.made),
                fe(self.kind.capacity()),
                if self.crowd > 1 { format!(", +{}% from {} joined", CROWD_BONUS * (self.crowd - 1), self.crowd) } else { String::new() }
            ),
            Kind::Solar | Kind::Wind => format!(
                "{name}: {}, {} FE made / {}",
                if self.gain_shown == 0 { "idle".to_owned() } else { format!("making {} FE/t", fe(self.gain_shown / 20)) },
                fe(self.made),
                fe(self.kind.capacity())
            ),
            Kind::Charger => format!(
                "{name}: {} / {} FE, looking after {} doll{}",
                fe(self.power),
                fe(self.kind.capacity()),
                self.charging,
                if self.charging == 1 { "" } else { "s" }
            ),
        }
    }
}

/// `12345` as `12,345`.
pub fn fe(n: u32) -> String {
    let s = n.to_string();
    let mut out = String::new();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(c);
    }
    out
}

pub fn item_name(item: &str) -> String {
    if let Some((fairy, count)) = crate::fairies::parse_jar(item) {
        return format!("a jar of {}", fairy.count_name(count));
    }
    match item {
        BLOOM => "Gensokyo Bloom",
        FAIRY_MILK => "Fairy Milk",
        NECTAR => "Bloom Nectar",
        other => other,
    }
    .to_owned()
}

// ---- The world's machines ----

#[derive(Debug, Default, PartialEq)]
pub struct Store {
    pub machines: Vec<Machine>,
}

impl Store {
    pub fn find(&self, dimension: &str, pos: [i32; 3]) -> Option<usize> {
        self.machines.iter().position(|m| m.dimension == dimension && m.pos == pos)
    }

    /// The machine at `pos`, added when the store doesn't know it yet.
    pub fn at(&mut self, kind: Kind, dimension: &str, pos: [i32; 3]) -> usize {
        match self.find(dimension, pos) {
            Some(i) if self.machines[i].kind == kind => i,
            Some(i) => {
                self.machines[i] = Machine::new(kind, dimension, pos);
                i
            }
            None => {
                self.machines.push(Machine::new(kind, dimension, pos));
                self.machines.len() - 1
            }
        }
    }

    /// Forgets the machine at `pos`, giving back what was in it.
    pub fn remove(&mut self, dimension: &str, pos: [i32; 3]) -> Option<Machine> {
        let i = self.find(dimension, pos)?;
        Some(self.machines.remove(i))
    }

    /// `kind dimension x y z power heat working seconds queue charging made steam` a line,
    /// tab-separated;
    /// the queue `,`-separated.
    pub fn encode(&self) -> String {
        self.machines
            .iter()
            .map(|m| {
                let (w, s) = m.working.as_ref().map_or(("", 0), |(i, s)| (i.as_str(), *s));
                format!(
                    "{}\t{}\t{}\t{}\t{}\t{}\t{}\t{w}\t{s}\t{}\t{}\t{}\t{}\n",
                    m.kind.code(),
                    m.dimension,
                    m.pos[0],
                    m.pos[1],
                    m.pos[2],
                    m.power,
                    m.heat,
                    m.queue.join(","),
                    m.charging,
                    m.made,
                    m.steam
                )
            })
            .collect()
    }

    pub fn decode(text: &str) -> Self {
        let machines = text
            .lines()
            .filter_map(|line| {
                let f: Vec<&str> = line.split('\t').collect();
                let (made, steam) = match f.as_slice() {
                    [.., made, steam] if f.len() == 13 => (made.parse().unwrap_or(0), steam.parse().unwrap_or(0)),
                    _ => (0, 0),
                };
                let [kind, dim, x, y, z, power, heat, w, s, queue, charging, ..] = f.as_slice() else { return None };
                let kind = Kind::from_code(kind)?;
                let working = (!w.is_empty()).then(|| ((*w).to_owned(), s.parse().unwrap_or(1)));
                Some(Machine {
                    kind,
                    dimension: (*dim).to_owned(),
                    pos: [x.parse().ok()?, y.parse().ok()?, z.parse().ok()?],
                    power: power.parse::<u32>().unwrap_or(0).min(kind.capacity()),
                    heat: heat.parse::<u32>().unwrap_or(0).min(HEAT_MAX),
                    queue: queue.split(',').filter(|q| !q.is_empty()).map(str::to_owned).take(QUEUE_MAX).collect(),
                    working,
                    charging: charging.parse().unwrap_or(0),
                    made: made.min(kind.capacity()),
                    steam: steam.min(STEAM_MAX),
                    warmth: 0,
                    water: 0,
                    gain: 0,
                    gain_shown: 0,
                    crowd: 1,
                })
            })
            .collect();
        Self { machines }
    }

    /// `dimension x y z` of every charger looking after dolls now, for Alice Dolls to heal them
    /// there and give them love.
    pub fn chargers(&self) -> String {
        self.machines
            .iter()
            .filter(|m| m.kind == Kind::Charger && m.charging > 0)
            .map(|m| format!("{}\t{}\t{}\t{}\n", m.dimension, m.pos[0], m.pos[1], m.pos[2]))
            .collect()
    }
}

/// Whether a doll at `at` is near the charger at `pos` (a cube about its middle).
pub fn near_charger(pos: [i32; 3], at: [f64; 3]) -> bool {
    (0..3).all(|i| (at[i] - (f64::from(pos[i]) + 0.5)).abs() <= CHARGER_RANGE)
}

/// A charger's second: it looks after the dolls near it while its power lasts.
pub fn charge(m: &mut Machine, dolls: u32) {
    let need = dolls * CHARGE_PER_DOLL;
    if dolls > 0 && m.power >= need {
        m.power -= need;
        m.charging = dolls;
    } else {
        m.charging = 0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const OW: &str = "minecraft:overworld";

    #[test]
    fn the_extractor_milks_a_fairy_and_gives_the_jar_back() {
        let mut m = Machine::new(Kind::Extractor, OW, [0, 64, 0]);
        // A jar from before jars held kinds is one common fairy: 1 milk a minute. It comes
        // back, or, milked dry, an empty jar does.
        assert!(m.insert(JAR_OF_FAIRY));
        assert!(m.insert(BLOOM));
        assert!(!m.insert(FAIRY_MILK), "milk is not extracted again");
        let mut out = Vec::new();
        for _ in 0..68 {
            out.extend(m.second());
        }
        let jar = "kappa_tech:jar_of_fairy|thmobs:fairy|1";
        assert_eq!((out.len(), out[0].as_str(), out[2].as_str()), (3, FAIRY_MILK, NECTAR));
        assert!(out[1] == jar || out[1] == FAIRY_JAR);
        assert!(!m.is_working());
    }

    #[test]
    fn rare_fairies_are_milked_for_more_and_sooner() {
        let mut m = Machine::new(Kind::Extractor, OW, [0, 64, 0]);
        let jar = "kappa_tech:jar_of_fairy|thmobs:sunflower_fairy|2";
        assert!(m.insert(jar));
        let mut out = Vec::new();
        for _ in 0..30 {
            out.extend(m.second());
        }
        assert_eq!(out.iter().filter(|i| *i == FAIRY_MILK).count(), 4);
        // The jar comes back, now and then with one fairy less.
        assert!(out.last().is_some_and(|j| j == jar || j == "kappa_tech:jar_of_fairy|thmobs:sunflower_fairy|1"));
        assert!(m.insert("kappa_tech:jar_of_fairy|thmobs:ice_fairy|8"));
        assert!(!m.insert("kappa_tech:jar_of_fairy|minecraft:pig|1"));
        assert_eq!(item_name("kappa_tech:jar_of_fairy|thmobs:ice_fairy|8"), "a jar of 8 Ice Fairies");
    }

    #[test]
    fn the_extractor_takes_no_more_than_sixteen() {
        let mut m = Machine::new(Kind::Extractor, OW, [0, 64, 0]);
        for _ in 0..QUEUE_MAX {
            assert!(m.insert(BLOOM));
        }
        assert!(!m.insert(BLOOM));
    }

    #[test]
    fn boiling_milk_gives_steam_and_a_little_power() {
        let mut m = Machine::new(Kind::Boiler, OW, [0, 64, 0]);
        assert!(m.insert(FAIRY_MILK));
        // No heat and no power: it stays cold.
        m.second();
        assert_eq!((m.made, m.is_working()), (0, false));
        assert!(m.insert(FIRE_CHARGE));
        for _ in 0..5 {
            m.second();
        }
        assert_eq!((m.made, m.steam, m.heat, m.is_working()), (150, 700, 150, false));
    }

    #[test]
    fn heating_milk_with_power_costs_more_than_boiling_gives_back_but_nectar_pays() {
        let milk = boil(FAIRY_MILK).unwrap();
        assert!(milk.fe * milk.secs < milk.heat * FE_PER_HEAT);
        let nectar = boil(NECTAR).unwrap();
        assert_eq!((nectar.steam, nectar.fe * nectar.secs), (0, 6_000));
        assert!(nectar.fe * nectar.secs >= 3 * nectar.heat * FE_PER_HEAT);
        let mut m = Machine::new(Kind::Boiler, OW, [0, 64, 0]);
        m.power = 10_000;
        m.insert(FAIRY_MILK);
        // Four seconds heating (25 heat a second), five boiling.
        for _ in 0..9 {
            m.second();
        }
        assert_eq!((m.power, m.made, m.is_working()), (10_000 - 400, 150, false));
    }

    #[test]
    fn a_burning_furnace_heats_for_nothing() {
        let mut m = Machine::new(Kind::Boiler, OW, [0, 64, 0]);
        m.insert(FAIRY_MILK);
        for _ in 0..9 {
            m.warmth = FURNACE_HEAT;
            m.second();
        }
        assert!(!m.is_working());
        m.warmth = FURNACE_HEAT;
        m.second();
        assert!(m.is_working());
        assert_eq!((m.power, m.heat, m.warmth), (0, 0, 0));
    }

    #[test]
    fn a_full_boiler_waits_and_loses_nothing_and_extra_steam_vents() {
        let mut m = Machine::new(Kind::Boiler, OW, [0, 64, 0]);
        m.made = Kind::Boiler.capacity() - 10;
        m.heat = 1000;
        m.steam = STEAM_MAX - 100;
        m.insert(FAIRY_MILK);
        m.second();
        assert_eq!(m.made, Kind::Boiler.capacity() - 10);
        assert!(m.is_working());
        m.made = 0;
        for _ in 0..5 {
            m.second();
        }
        assert_eq!((m.made, m.steam), (150, STEAM_MAX));
    }

    #[test]
    fn fuel_beyond_the_most_heat_is_refused() {
        let mut m = Machine::new(Kind::Boiler, OW, [0, 64, 0]);
        for _ in 0..10 {
            assert!(m.insert(LAVA_BUCKET));
        }
        assert!(!m.insert(LAVA_BUCKET));
        assert!(!m.insert(FIRE_CHARGE));
    }

    #[test]
    fn turbines_joined_in_water_speed_each_other_up() {
        // A 4x4 square: sixteen joined, each +105%; a 1x16 line the same; two apart, none.
        let square: Vec<[i32; 3]> = (0..16).map(|i| [i % 4, 64, i / 4]).collect();
        assert!(crowds(&square).iter().all(|&n| n == 16));
        let line: Vec<[i32; 3]> = (0..16).map(|i| [i, 64, 0]).collect();
        assert!(crowds(&line).iter().all(|&n| n == 16));
        assert_eq!(crowds(&[[0, 64, 0], [2, 64, 0], [3, 64, 0]]), vec![1, 2, 2]);
        // Corners don't join.
        assert_eq!(crowds(&[[0, 64, 0], [1, 64, 1]]), vec![1, 1]);
        assert_eq!(water_power(4, 1), 4 * WATER_FE);
        assert_eq!(water_power(2, 2), 2 * WATER_FE * 107 / 100);
        assert_eq!(water_power(2, 16), 2 * WATER_FE * 205 / 100);
        let mut t = Machine::new(Kind::Turbine, OW, [0, 64, 0]);
        t.water = 2;
        t.crowd = 2;
        t.second();
        assert_eq!((t.made, t.crowd), (water_power(2, 2), 1));
    }

    #[test]
    fn a_turbine_turns_steam_and_water_into_power() {
        let mut t = Machine::new(Kind::Turbine, OW, [0, 64, 0]);
        assert!(!t.accepts(FAIRY_MILK));
        t.second();
        assert_eq!(t.made, 0);
        t.water = 2;
        t.second();
        assert_eq!((t.made, t.water), (2 * WATER_FE, 0));
        t.water = 9;
        t.second();
        assert_eq!(t.made, 8 * WATER_FE);
        t.made = 0;
        t.steam = 1_000;
        t.second();
        assert_eq!((t.steam, t.made), (600, 160));
        assert_eq!(t.steam_room(), TURBINE_STEAM_MAX - 600);
        assert_eq!((t.room(), t.spare()), (0, 160));
        // A full turbine keeps its steam.
        t.made = Kind::Turbine.capacity();
        t.second();
        assert_eq!(t.steam, 600);
        // A milk's steam makes more than it cost to heat with power.
        let b = boil(FAIRY_MILK).unwrap();
        assert!(b.fe * b.secs + b.steam * b.secs * FE_PER_100_STEAM / 100 > b.heat * FE_PER_HEAT);
    }

    #[test]
    fn boilers_give_what_they_make_and_take_power_to_heat_with() {
        let mut boiler = Machine::new(Kind::Boiler, OW, [0, 64, 0]);
        let mut charger = Machine::new(Kind::Charger, OW, [1, 64, 0]);
        let mut extractor = Machine::new(Kind::Extractor, OW, [2, 64, 0]);
        boiler.made = 12_000;
        assert_eq!(boiler.give(7_000), 7_000);
        assert_eq!(boiler.made, 5_000);
        assert_eq!(boiler.take(30_000), Kind::Boiler.capacity());
        assert_eq!((boiler.made, boiler.room()), (5_000, 0));
        assert_eq!(charger.take(7_000), 5_000);
        assert_eq!((charger.room(), charger.give(10)), (0, 0));
        assert_eq!((extractor.take(5), extractor.give(5)), (0, 0));
    }

    #[test]
    fn a_charger_spends_power_only_while_dolls_are_near() {
        let mut m = Machine::new(Kind::Charger, OW, [0, 64, 0]);
        m.power = 12;
        charge(&mut m, 0);
        assert_eq!((m.power, m.charging), (12, 0));
        charge(&mut m, 2);
        assert_eq!((m.power, m.charging), (2, 2));
        charge(&mut m, 1);
        assert_eq!((m.power, m.charging), (2, 0));
        assert!(near_charger([0, 64, 0], [8.5, 64.0, -7.5]));
        assert!(!near_charger([0, 64, 0], [9.0, 64.0, 0.5]));
    }

    #[test]
    fn the_store_survives_a_round_trip() {
        let mut s = Store::default();
        let i = s.at(Kind::Boiler, OW, [1, 2, 3]);
        s.machines[i].insert(LAVA_BUCKET);
        s.machines[i].insert(FAIRY_MILK);
        s.machines[i].insert(NECTAR);
        s.machines[i].second();
        s.machines[i].second();
        s.machines[i].power = 77;
        assert!(s.machines[i].made > 0 && s.machines[i].steam > 0);
        let j = s.at(Kind::Charger, "minecraft:the_nether", [-4, 5, 6]);
        s.machines[j].charging = 3;
        assert_eq!(Store::decode(&s.encode()), s);
        assert_eq!(s.chargers(), "minecraft:the_nether\t-4\t5\t6\n");
        assert!(Store::decode("junk\nH\tx\t1\t2\n").machines.is_empty());
        // A line from before boilers made steam reads with none.
        let old = Store::decode("H\tminecraft:overworld\t0\t1\t2\t5\t6\t\t0\t\t0\n");
        assert_eq!((old.machines[0].power, old.machines[0].made, old.machines[0].steam), (5, 0, 0));
        assert_eq!(s.at(Kind::Boiler, OW, [1, 2, 3]), i);
        assert!(s.remove(OW, [1, 2, 3]).is_some() && s.remove(OW, [1, 2, 3]).is_none());
    }

    #[test]
    fn numbers_read_well() {
        assert_eq!(fe(0), "0");
        assert_eq!(fe(500_000), "500,000");
        assert_eq!(fe(1234), "1,234");
    }

    #[test]
    fn generators_make_what_mekanisms_make() {
        // Solar: 5 FE a tick in sun; a fifth in rain; none at night or roofed.
        assert_eq!(solar_second(true, true, false), 5 * 20);
        assert_eq!(solar_second(true, true, true), 20);
        assert_eq!(solar_second(false, true, false), 0);
        assert_eq!(solar_second(true, false, false), 0);
        // Wind: 4 FE a tick low down to 16 at the top.
        assert_eq!(wind_tick(0), 4);
        assert_eq!(wind_tick(WIND_LOW_Y), 4);
        assert_eq!(wind_tick(WIND_HIGH_Y), 16);
        assert_eq!(wind_tick(320), 16);
        assert!(wind_tick(140) > 4 && wind_tick(140) < 16);
        // Slow, but each far quicker than a turbine with a side or two in water.
        assert!(solar_second(true, true, false) >= 5 * water_power(2, 1));
        assert!(wind_tick(WIND_LOW_Y) * 20 >= 4 * water_power(2, 1));
        // A second's power, kept up to its capacity, for pipes and neighbours to take.
        let mut g = Machine::new(Kind::Wind, OW, [0, 200, 0]);
        g.gain = wind_tick(200) * 20;
        g.second();
        assert_eq!((g.made, g.gain, g.spare()), (wind_tick(200) * 20, 0, wind_tick(200) * 20));
        g.gain = 1_000_000;
        g.second();
        assert_eq!(g.made, Kind::Wind.capacity());
        assert_eq!(g.give(500), 500);
        assert_eq!(g.room(), 0);
        assert!(g.status().contains("making"));
        let store = Store { machines: vec![g, Machine::new(Kind::Solar, OW, [1, 64, 1])] };
        let back = Store::decode(&store.encode());
        assert_eq!(back.machines.iter().map(|m| (m.kind, m.made)).collect::<Vec<_>>(),
                   vec![(Kind::Wind, Kind::Wind.capacity() - 500), (Kind::Solar, 0)]);
    }

}
