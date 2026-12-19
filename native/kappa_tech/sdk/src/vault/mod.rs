//! Vaults, after Vault Hunters (Iskall85's, used with permission; the run's rules after its
//! public Season 1 source, GPL-3.0, its rooms, chests and altar's list from the 3rd Edition).
//!
//! A Vault Altar (`altar.rs`) makes a Vault Crystal, and a crystal used on a frame (`portal.rs`)
//! opens one vault: a level of its own (`rooms.rs`), made for that crystal and deleted once
//! everyone has left it. Friends have a minute from the first one in to follow, then the portal
//! is gone.
//!
//! The 25 minutes run from when someone leaves the start room. Three obelisks lit call the
//! vault's guardian; it beaten, its crate is there to loot and everyone is taken home soon after.
//! The start room's portal goes home at any time. Out of time is death, and what a player drops
//! dying in a vault is kept (`lost.rs`) for a Vault Rock to bring back.
//!
//! All of it is in `<world>/kappa_tech/vaults.tsv`, so a restart picks the vaults up again.

mod altar;
mod loot;
mod lost;
mod portal;
mod rooms;

use std::collections::{BTreeMap, HashMap};
use std::path::PathBuf;
use std::sync::{LazyLock, Mutex};

use mod_api::{
    ActiveEffect, BlockClick, BlockUpdateFlags, BossBarColor, BossBarRef, DimensionSettings, EntityRef, Flow, LevelRef,
    LivingDropsEvent, LivingRef, MobRef, PlayerRef, Registrar, RuntimeGenerator, RuntimeLevel, RuntimeLevelError,
    ServerHost, SpawnReason, Text,
};

use rooms::{Mobs, Vault, mix};

pub use altar::{ALTAR, CRYSTAL, ROCK};
pub use loot::{CHESTS, CRATE};
pub use rooms::OBELISK;

const TYPE: &str = "kappa_tech:vault";
/// Seconds in a vault, and those left once its guardian is beaten.
const TIME: i32 = 25 * 60;
const AFTER_BOSS: i32 = 30;
/// Seconds the portal stays open after the first one in.
const DOOR: i32 = 60;
const OBELISKS: u32 = 3;
/// Vaults open at once; the server has room for 64 levels of all mods'.
const MOST_VAULTS: usize = 24;
const MOB_TAG: &str = "kappa_tech.vault_mob";
const BOSS_TAG: &str = "kappa_tech.vault_boss";

// ---- What is kept ----

/// A working altar: whose it is, what it asks for (item, how many, how many it has), and the
/// ticks its crystal has been forming.
#[derive(Clone, Debug, PartialEq)]
pub struct Asks {
    pub player: u128,
    pub needs: Vec<(String, u32, u32)>,
    pub infusing: u32,
}

/// Vaults won and crystals made.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Hunter {
    pub won: u32,
    pub crystals: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Phase {
    Running,
    Boss,
    Won,
    Over,
}

const PHASES: [Phase; 4] = [Phase::Running, Phase::Boss, Phase::Won, Phase::Over];

/// What makes one vault unlike the next.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Modifier {
    Plentiful,
    Extended,
    Hurried,
    Swift,
    Slowed,
    Hasty,
    Furious,
    Weakened,
}

const MODIFIERS: [(Modifier, &str, &str); 8] = [
    (Modifier::Plentiful, "Plentiful", "half as much loot again"),
    (Modifier::Extended, "Extended", "5 more minutes"),
    (Modifier::Hurried, "Hurried", "5 fewer minutes"),
    (Modifier::Swift, "Swift", "you move faster"),
    (Modifier::Slowed, "Slowed", "you move slower"),
    (Modifier::Hasty, "Hasty", "you dig faster"),
    (Modifier::Furious, "Furious", "half as many mobs again"),
    (Modifier::Weakened, "Weakened", "you hit softer"),
];

#[derive(Clone, Debug, PartialEq)]
struct Member {
    player: u128,
    inside: bool,
    /// Where they came from, and go back to.
    dimension: String,
    at: [f64; 3],
    /// The tick they went in, this session.
    since: u64,
}

/// An open vault.
#[derive(Clone, Debug, PartialEq)]
struct Run {
    vault: Vault,
    /// The vaults its opener had won: how hard it is.
    power: u32,
    modifiers: Vec<Modifier>,
    /// Its portal.
    dimension: String,
    cells: Vec<[i32; 3]>,
    /// Seconds until the portal goes: none before the first one in, 0 once gone.
    door: Option<i32>,
    started: bool,
    total: i32,
    left: i32,
    lit: u32,
    phase: Phase,
    members: Vec<Member>,
}

#[derive(Default, Debug, PartialEq)]
pub struct State {
    next: u32,
    pub hunters: BTreeMap<u128, Hunter>,
    pub altars: HashMap<(String, [i32; 3]), Asks>,
    runs: Vec<Run>,
}

fn numbers<T: std::str::FromStr, const N: usize>(text: &str) -> Option<[T; N]> {
    text.split(',').map(|v| v.parse().ok()).collect::<Option<Vec<T>>>()?.try_into().ok()
}

fn joined<T: ToString>(values: &[T]) -> String {
    values.iter().map(T::to_string).collect::<Vec<_>>().join(",")
}

impl State {
    fn encode(&self) -> String {
        let mut out = format!("next\t{}\n", self.next);
        for (p, h) in &self.hunters {
            out += &format!("hunter\t{p:x}\t{}\t{}\n", h.won, h.crystals);
        }
        let mut altars: Vec<_> = self.altars.iter().collect();
        altars.sort_by(|a, b| a.0.cmp(b.0));
        for ((d, pos), a) in altars {
            let needs: Vec<String> = a.needs.iter().map(|(i, n, h)| format!("{i} {n} {h}")).collect();
            out += &format!("altar\t{d}\t{}\t{:x}\t{}\t{}\n", joined(pos), a.player, a.infusing, needs.join(","));
        }
        for r in &self.runs {
            let cells: Vec<String> = r.cells.iter().map(|c| joined(c)).collect();
            let modifiers: Vec<usize> = r.modifiers.iter().filter_map(|m| MODIFIERS.iter().position(|x| x.0 == *m)).collect();
            let phase = PHASES.iter().position(|p| *p == r.phase).unwrap_or(0);
            out += &format!(
                "vault\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{phase}\n",
                r.vault.id(),
                r.power,
                joined(&modifiers),
                r.dimension,
                cells.join(";"),
                r.door.map_or_else(|| "-".to_owned(), |d| d.to_string()),
                u8::from(r.started),
                r.total,
                r.left,
                r.lit,
            );
            for m in &r.members {
                out += &format!("member\t{:x}\t{}\t{}\t{}\n", m.player, u8::from(m.inside), m.dimension, joined(&m.at));
            }
        }
        out
    }

    fn decode(text: &str) -> Self {
        let mut s = Self::default();
        for line in text.lines() {
            let f: Vec<&str> = line.split('\t').collect();
            let _ = s.read(&f);
        }
        s
    }

    fn read(&mut self, f: &[&str]) -> Option<()> {
        match *f.first()? {
            "next" => self.next = f.get(1)?.parse().ok()?,
            "hunter" => {
                let hunter = Hunter { won: f.get(2)?.parse().ok()?, crystals: f.get(3)?.parse().ok()? };
                self.hunters.insert(u128::from_str_radix(f.get(1)?, 16).ok()?, hunter);
            }
            "altar" => {
                let needs = f.get(5)?.split(',').filter_map(|n| {
                    let mut n = n.split(' ');
                    Some((n.next()?.to_owned(), n.next()?.parse().ok()?, n.next()?.parse().ok()?))
                });
                let asks = Asks { player: u128::from_str_radix(f.get(3)?, 16).ok()?, infusing: f.get(4)?.parse().ok()?, needs: needs.collect() };
                self.altars.insert((f.get(1)?.to_string(), numbers(f.get(2)?)?), asks);
            }
            "vault" => self.runs.push(Run {
                vault: Vault::parse(f.get(1)?)?,
                power: f.get(2)?.parse().ok()?,
                modifiers: f.get(3)?.split(',').filter_map(|m| Some(MODIFIERS.get(m.parse::<usize>().ok()?)?.0)).collect(),
                dimension: f.get(4)?.to_string(),
                cells: f.get(5)?.split(';').filter_map(numbers).collect(),
                door: f.get(6)?.parse().ok(),
                started: *f.get(7)? == "1",
                total: f.get(8)?.parse().ok()?,
                left: f.get(9)?.parse().ok()?,
                lit: f.get(10)?.parse().ok()?,
                phase: *PHASES.get(f.get(11)?.parse::<usize>().ok()?)?,
                members: Vec::new(),
            }),
            "member" => {
                let member = Member {
                    player: u128::from_str_radix(f.get(1)?, 16).ok()?,
                    inside: *f.get(2)? == "1",
                    dimension: f.get(3)?.to_string(),
                    at: numbers(f.get(4)?)?,
                    since: 0,
                };
                self.runs.last_mut()?.members.push(member);
            }
            _ => {}
        }
        Some(())
    }
}

static STORE: LazyLock<Mutex<Option<(PathBuf, State)>>> = LazyLock::new(Default::default);
/// The open vaults' boss bars, by their number.
static BARS: LazyLock<Mutex<HashMap<u32, BossBarRef>>> = LazyLock::new(Default::default);

/// Runs `f` on the open world's vaults, read first when another world's are in memory. Saved when
/// `f` says so.
pub fn store<R>(host: &dyn ServerHost, f: impl FnOnce(&mut State) -> (R, bool)) -> Option<R> {
    let path = crate::folder(host)?.join("vaults.tsv");
    let mut guard = STORE.lock().ok()?;
    if guard.as_ref().is_none_or(|(p, _)| *p != path) {
        *guard = Some((path.clone(), State::decode(&std::fs::read_to_string(&path).unwrap_or_default())));
        if let Ok(mut bars) = BARS.lock() {
            bars.clear();
        }
    }
    let (_, state) = guard.as_mut()?;
    let (result, save) = f(state);
    if save {
        crate::write(&path, &state.encode());
    }
    Some(result)
}

/// A number no two calls share, to roll dice from.
pub fn now() -> u64 {
    static CALLS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let time = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_nanos() as u64);
    mix(time, CALLS.fetch_add(1, std::sync::atomic::Ordering::Relaxed))
}

pub fn in_vault(dimension: &str) -> bool {
    dimension.starts_with(rooms::PREFIX)
}

// ---- Registration ----

pub fn register(r: &mut dyn Registrar) {
    let generator = rooms::Generator::new(r);
    r.register_chunk_generator("vault", generator);
    // The type every vault's own level takes.
    r.register_dimension(
        "vault",
        DimensionSettings {
            generator: TYPE.into(),
            min_y: 0,
            height: rooms::HEIGHT,
            logical_height: rooms::HEIGHT,
            has_skylight: false,
            has_ceiling: true,
            has_fixed_time: true,
            ambient_light: 0.2,
            biome: "minecraft:the_void".into(),
            can_start_raid: false,
            monster_spawn_light_level: (0, 0),
            monster_spawn_block_light_limit: 0,
            sky_color: Some("#000000".into()),
            fog_color: Some("#0a0612".into()),
            ..Default::default()
        },
    );
    for block in CHESTS.iter().copied().chain([CRATE]) {
        let kind = r.block_entity_type(block.trim_start_matches("kappa_tech:")).blocks(&[block]).build();
        let _ = r.block_entity_part(&kind, loot::ChestPart);
        let key = r.block_key(block);
        r.block_container(&key, loot::container(block));
    }
    let _ = r.declare_biome_modifier(
        "vault_rock_ore",
        mod_api::BiomeModifier {
            biomes: vec!["#minecraft:is_overworld".into()],
            operation: mod_api::BiomeModifierOperation::AddFeatures {
                features: vec!["kappa_tech:vault_rock_ore".into()],
                step: "underground_ores".into(),
            },
        },
    );
}

// ---- Clicks ----

pub fn click_block(host: &mut dyn ServerHost, click: &BlockClick<'_>) -> Option<()> {
    if altar::click_block(host, click).is_some()
        || loot::click_block(host, click).is_some()
        || click_obelisk(host, click).is_some()
    {
        return Some(());
    }
    if click.stack.is_some_and(|s| s.item().id(host) == CRYSTAL) {
        if crate::fresh_click(click.player) {
            open_vault(host, click);
        }
        return Some(());
    }
    None
}

/// A Vault Crystal used on `click`: its portal filled and its vault opened.
fn open_vault(host: &mut dyn ServerHost, click: &BlockClick<'_>) -> Option<()> {
    let player = host.player(click.player)?;
    let level = player.level(host)?;
    let dimension = level.dimension_id().to_owned();
    if in_vault(&dimension) {
        crate::action_bar(host, click.player, "A crystal doesn't open in a vault");
        return None;
    }
    let Some((cells, along_x)) = portal::framed(host, level, click) else {
        crate::action_bar(host, click.player, "Use it on a frame of blackstone or vault stone, 2 by 3 inside or more");
        return None;
    };
    let roll = now();
    let (vault, power, open) = store(host, |s| {
        let power = s.hunters.get(&click.player).map_or(0, |h| h.won);
        s.next += 1;
        ((Vault::new(s.next, power, roll), power, s.runs.len()), true)
    })?;
    if open >= MOST_VAULTS {
        crate::action_bar(host, click.player, "Too many vaults are open: try again when one has closed");
        return None;
    }
    let opened = host.runtime_levels().open(&vault.id(), level_of(&vault));
    if opened.is_err() {
        crate::action_bar(host, click.player, "The vault wouldn't open");
        return None;
    }
    if !portal::fill(host, level, &cells, along_x) || !crate::take_from_hand(host, click.player, click.hand) {
        portal::take_down(host, level, cells[0]);
        let _ = host.runtime_levels().delete(&vault.id());
        return None;
    }
    let modifiers = roll_modifiers(roll);
    let extra = |m, n| if modifiers.contains(&m) { n } else { 0 };
    let total = TIME + extra(Modifier::Extended, 300) - extra(Modifier::Hurried, 300);
    let at = cells[0];
    store(host, |s| {
        s.runs.push(Run {
            vault,
            power,
            modifiers,
            dimension,
            cells,
            door: None,
            started: false,
            total,
            left: total,
            lit: 0,
            phase: Phase::Running,
            members: Vec::new(),
        });
        ((), true)
    });
    crate::sound(host, level, at, "minecraft:block.end_portal.spawn", 0.7, 1.2);
    Some(())
}

fn level_of(vault: &Vault) -> RuntimeLevel {
    RuntimeLevel::new(TYPE, RuntimeGenerator::Mod(TYPE.into()), i64::from(vault.salt))
}

/// Up to three different modifiers, never two that undo each other.
fn roll_modifiers(roll: u64) -> Vec<Modifier> {
    let undo = [(Modifier::Extended, Modifier::Hurried), (Modifier::Swift, Modifier::Slowed)];
    let mut out: Vec<Modifier> = Vec::new();
    for i in 0..mix(roll, 20) % 4 {
        let m = MODIFIERS[(mix(roll, 21 + i) % MODIFIERS.len() as u64) as usize].0;
        let clash = undo.iter().any(|(a, b)| (m == *a && out.contains(b)) || (m == *b && out.contains(a)));
        if !out.contains(&m) && !clash {
            out.push(m);
        }
    }
    out
}

fn click_obelisk(host: &mut dyn ServerHost, click: &BlockClick<'_>) -> Option<()> {
    let level = host.player(click.player)?.level(host)?;
    if crate::block_at(host, level, click.pos)? != OBELISK {
        return None;
    }
    let dimension = level.dimension_id().to_owned();
    if !crate::fresh_click(click.player) || !in_vault(&dimension) {
        return Some(());
    }
    let lit = level.block_property(host, click.pos, "lit").as_deref() == Some("true");
    let run = find(host, &dimension)?;
    if lit {
        // Its guardian lost some way (it can't be beaten twice): a lit obelisk calls it again.
        if run.phase == Phase::Boss && !boss_about(host, level) {
            summon(host, level, click.pos, &run);
        }
        return Some(());
    }
    if run.phase != Phase::Running {
        return Some(());
    }
    let state = host.block_state_id(&format!("{OBELISK}[lit=true]"))?;
    if !level.set_block(host, click.pos, state, BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS).unwrap_or(false) {
        return Some(());
    }
    let all = run.lit + 1 >= OBELISKS;
    change(host, &dimension, |r| {
        r.lit += 1;
        if all {
            r.phase = Phase::Boss;
        }
    });
    crate::sound(host, level, click.pos, "minecraft:block.end_portal_frame.fill", 1.0, 0.8);
    if all {
        tell_all(host, &dimension, "§cThe last obelisk is lit: the vault's guardian wakes!");
        summon(host, level, click.pos, &run);
    } else {
        tell_all(host, &dimension, &format!("§dAn obelisk is lit: {} of {OBELISKS}", run.lit + 1));
    }
    Some(())
}

fn find(host: &dyn ServerHost, dimension: &str) -> Option<Run> {
    store(host, |s| (s.runs.iter().find(|r| r.vault.id() == dimension).cloned(), false)).flatten()
}

fn change(host: &dyn ServerHost, dimension: &str, f: impl FnOnce(&mut Run)) {
    store(host, |s| {
        if let Some(r) = s.runs.iter_mut().find(|r| r.vault.id() == dimension) {
            f(r);
        }
        ((), true)
    });
}

/// The players in the level `dimension`.
fn inside(host: &dyn ServerHost, dimension: &str) -> Vec<PlayerRef> {
    let all = host.players().server_players();
    all.into_iter().filter(|p| p.level(host).is_some_and(|l| l.dimension_id() == dimension)).collect()
}

fn tell_all(host: &mut dyn ServerHost, dimension: &str, line: &str) {
    for p in inside(host, dimension) {
        let _ = p.tell(host, Text::literal(line.to_owned()));
    }
}

// ---- Mobs ----

/// A theme's mobs, and its guardian.
fn kinds(mobs: Mobs) -> (&'static [&'static str], &'static str) {
    match mobs {
        Mobs::Cave => (&["minecraft:zombie", "minecraft:skeleton", "minecraft:spider", "minecraft:creeper", "minecraft:cave_spider"], "minecraft:zombie"),
        Mobs::Ice => (&["minecraft:stray", "minecraft:zombie", "minecraft:skeleton"], "minecraft:stray"),
        Mobs::Desert => (&["minecraft:husk", "minecraft:spider", "minecraft:skeleton"], "minecraft:husk"),
        Mobs::Nether => (&["minecraft:wither_skeleton", "minecraft:blaze", "minecraft:magma_cube", "minecraft:skeleton"], "minecraft:wither_skeleton"),
        Mobs::End => (&["minecraft:endermite", "minecraft:skeleton", "minecraft:zombie"], "minecraft:ravager"),
        Mobs::Haunted => (&["minecraft:zombie_villager", "minecraft:witch", "minecraft:skeleton", "minecraft:vindicator"], "minecraft:vindicator"),
        Mobs::Forest => (&["minecraft:zombie", "minecraft:spider", "minecraft:pillager", "minecraft:creeper"], "minecraft:zombie_villager"),
    }
}

fn tagged(host: &dyn ServerHost, entity: EntityRef, tag: &str) -> bool {
    entity.tags(host).is_some_and(|t| t.iter().any(|t| t == tag))
}

fn boss_about(host: &dyn ServerHost, level: LevelRef) -> bool {
    level.all_entities(host).unwrap_or_default().into_iter().any(|e| tagged(host, e, BOSS_TAG))
}

fn scaled(host: &mut dyn ServerHost, mob: EntityRef, health: f64, damage: f64) {
    let living = LivingRef::new(mob);
    for (attribute, by) in [("minecraft:max_health", health), ("minecraft:attack_damage", damage)] {
        if let Some(base) = living.attribute_base(host, attribute) {
            living.set_attribute_base(host, attribute, base * by);
        }
    }
    if let Some(full) = living.max_health(host) {
        living.set_health(host, full);
    }
}

fn standing(spot: [i32; 3]) -> [f64; 3] {
    [f64::from(spot[0]) + 0.5, f64::from(spot[1]), f64::from(spot[2]) + 0.5]
}

/// The vault's guardian, by the obelisk lit last: one of its mobs, twice the size, as Vault
/// Hunters' bosses.
fn summon(host: &mut dyn ServerHost, level: LevelRef, at: [i32; 3], run: &Run) {
    let kind = kinds(rooms::THEMES[run.vault.theme].1).1;
    let spot = spot_near(host, level, at, 2, 6).unwrap_or([at[0], at[1] + 1, at[2]]);
    let Some(boss) = level.spawn_mob(host, kind, standing(spot), SpawnReason::Structure) else { return };
    boss.add_tag(host, BOSS_TAG);
    MobRef::new(boss).set_persistence_required(host);
    let living = LivingRef::new(boss);
    let power = f64::from(run.power);
    let health = (150.0 + 25.0 * power).min(1024.0);
    living.set_attribute_base(host, "minecraft:scale", 2.0);
    living.set_attribute_base(host, "minecraft:max_health", health);
    living.set_attribute_base(host, "minecraft:attack_damage", 8.0 + power);
    living.set_attribute_base(host, "minecraft:knockback_resistance", 0.7);
    living.set_health(host, health as f32);
    let _ = boss.set_custom_name(host, Some(Text::literal("§4Vault Guardian")));
    crate::sound(host, level, spot, "minecraft:entity.wither.spawn", 0.8, 1.2);
}

fn open_block(block: &str) -> bool {
    matches!(block, "minecraft:air" | "minecraft:cave_air" | "minecraft:void_air")
}

/// Somewhere to stand `least` to `most` blocks from `at`, not far above or below it.
fn spot_near(host: &dyn ServerHost, level: LevelRef, at: [i32; 3], least: u64, most: u64) -> Option<[i32; 3]> {
    (0..6).find_map(|_| {
        let roll = now();
        let angle = ((roll % 360) as f64).to_radians();
        let far = (least + mix(roll, 1) % (most - least + 1)) as f64;
        let (x, z) = (at[0] + (angle.cos() * far).round() as i32, at[2] + (angle.sin() * far).round() as i32);
        let mut room = 0;
        for y in (at[1] - 5..=at[1] + 4).rev() {
            let block = crate::block_at(host, level, [x, y, z])?;
            if open_block(&block) {
                room += 1;
                continue;
            }
            let bad = matches!(block.as_str(), "minecraft:lava" | "minecraft:water" | "minecraft:fire" | "minecraft:cactus");
            if room >= 2 && !bad {
                return Some([x, y + 1, z]);
            }
            room = 0;
        }
        None
    })
}

/// How far from a player mobs come, and how many may be about them.
struct Crowd {
    least: u64,
    most: u64,
    cap: usize,
}

/// One more of the vault's mobs by `at`, unless there are enough about.
fn spawn_by(host: &mut dyn ServerHost, level: LevelRef, at: [f64; 3], run: &Run, crowd: &Crowd) {
    let near = level.entities_in(host, at.map(|c| c - 24.0), at.map(|c| c + 24.0)).unwrap_or_default();
    if near.into_iter().filter(|e| tagged(host, *e, MOB_TAG)).count() >= crowd.cap {
        return;
    }
    let Some(spot) = spot_near(host, level, at.map(|c| c.floor() as i32), crowd.least, crowd.most) else { return };
    let choice = kinds(rooms::THEMES[run.vault.theme].1).0;
    let kind = choice[(now() % choice.len() as u64) as usize];
    if let Some(mob) = level.spawn_mob(host, kind, standing(spot), SpawnReason::Structure) {
        mob.add_tag(host, MOB_TAG);
        let power = f64::from(run.power.min(100));
        scaled(host, mob, 1.0 + power * 0.06, 1.0 + power * 0.04);
    }
}

/// A trapped chest: mobs round whoever opened it.
fn ambush(host: &mut dyn ServerHost, level: LevelRef, at: [f64; 3]) {
    if let Some(run) = find(host, level.dimension_id()) {
        for _ in 0..3 {
            spawn_by(host, level, at, &run, &Crowd { least: 2, most: 5, cap: 24 });
        }
    }
}

// ---- Deaths ----

/// Something died: the vault is won when it is its guardian.
pub fn died(host: &mut dyn ServerHost, entity: u32) {
    let Some(entity) = host.entity(entity) else { return };
    if !tagged(host, entity, BOSS_TAG) {
        return;
    }
    let (Some(level), Some(at)) = (entity.level(host), entity.position(host)) else { return };
    let dimension = level.dimension_id().to_owned();
    let Some(run) = find(host, &dimension).filter(|r| r.phase == Phase::Boss) else { return };
    let winners: Vec<u128> = inside(host, &dimension).into_iter().map(PlayerRef::uuid).collect();
    store(host, |s| {
        if let Some(r) = s.runs.iter_mut().find(|r| r.vault == run.vault) {
            r.phase = Phase::Won;
            r.left = r.left.min(AFTER_BOSS);
        }
        for w in &winners {
            s.hunters.entry(*w).or_default().won += 1;
        }
        ((), true)
    });
    let mut pos = at.map(|c| c.floor() as i32);
    for _ in 0..3 {
        if crate::block_at(host, level, pos).is_some_and(|b| open_block(&b)) {
            break;
        }
        pos[1] += 1;
    }
    let bonus = run.modifiers.contains(&Modifier::Plentiful);
    loot::put_crate(host, level, pos, run.power, bonus, winners.len());
    crate::sound(host, level, pos, "minecraft:ui.toast.challenge_complete", 1.0, 1.0);
    tell_all(host, &dimension, &format!("§aThe vault is beaten!§r Its crate is where the guardian fell. You go home in {AFTER_BOSS} seconds."));
}

/// What a player dying in a vault drops is kept for them instead.
pub fn drops(host: &mut dyn ServerHost, event: &mut LivingDropsEvent<'_>) -> Flow {
    let Some(player) = event.player.and_then(|p| host.player(p)) else { return Flow::Continue };
    if !player.level(host).is_some_and(|l| in_vault(l.dimension_id())) || event.drops.is_empty() {
        return Flow::Continue;
    }
    let stacks: Vec<_> = event.drops.iter().map(|d| d.stack.clone()).collect();
    if !lost::keep(host, player.uuid(), &stacks) {
        return Flow::Continue;
    }
    let _ = player.tell(host, Text::literal("§eYour things stay behind in the vault. Use a Vault Rock on a Vault Altar to bring them back."));
    Flow::Cancel
}

/// A block broken by the acting player.
pub fn broken(host: &mut dyn ServerHost, pos: [i32; 3], block: &str) {
    let Some(level) = host.players().acting_player().and_then(|p| p.level(host)) else { return };
    if block == ALTAR {
        altar::broken(host, level, pos);
    } else {
        loot::broken(host, level, pos, block);
    }
}

// ---- The run ----

pub fn tick(host: &mut dyn ServerHost, tick: u64) {
    if tick % 2 == 0 {
        walk(host, tick);
    }
    if tick % 10 == 0 {
        altar::tick(host);
    }
    if tick % 20 == 0 {
        second(host, tick);
    }
}

/// Players standing in a vault portal go through it.
fn walk(host: &mut dyn ServerHost, tick: u64) {
    for player in host.players().server_players() {
        let (Some(level), Some(at)) = (player.level(host), player.entity().position(host)) else { continue };
        let feet = at.map(|c| c.floor() as i32);
        if crate::block_at(host, level, feet).as_deref() != Some(portal::PORTAL) {
            continue;
        }
        let dimension = level.dimension_id().to_owned();
        if in_vault(&dimension) {
            let member = find(host, &dimension).and_then(|r| r.members.into_iter().find(|m| m.player == player.uuid()));
            if member.is_none_or(|m| tick.saturating_sub(m.since) > 60) {
                go_home(host, player, &dimension);
            }
        } else {
            enter(host, player, level, at, tick);
        }
    }
}

fn enter(host: &mut dyn ServerHost, player: PlayerRef, level: LevelRef, at: [f64; 3], tick: u64) {
    let feet = at.map(|c| c.floor() as i32);
    let dimension = level.dimension_id().to_owned();
    let run = store(host, |s| (s.runs.iter().find(|r| r.dimension == dimension && r.cells.contains(&feet)).cloned(), false)).flatten();
    let Some(run) = run.filter(|r| r.door != Some(0)) else {
        // Its vault closed while no one was here to see it go.
        portal::take_down(host, level, feet);
        return;
    };
    let uuid = player.uuid();
    if run.members.iter().any(|m| m.player == uuid) {
        crate::action_bar(host, uuid, "You have already been in this vault");
        return;
    }
    let id = run.vault.id();
    if !host.runtime_levels().is_open(&id) {
        let _ = host.runtime_levels().open(&id, level_of(&run.vault));
        crate::action_bar(host, uuid, "The vault is opening...");
        return;
    }
    if !player.entity().teleport_to_level(host, &id, rooms::SPAWN, Some([0.0, 0.0])) {
        crate::action_bar(host, uuid, "The vault wouldn't let you in");
        return;
    }
    change(host, &id, |r| {
        r.door.get_or_insert(DOOR);
        r.members.push(Member { player: uuid, inside: true, dimension, at, since: tick });
    });
    let theme = rooms::THEMES[run.vault.theme].0;
    let mut line = format!("§d§lThe Vault§r: {theme}. Light {OBELISKS} obelisks and beat the guardian. The time starts when you leave this room.");
    for m in &run.modifiers {
        if let Some((_, name, what)) = MODIFIERS.iter().find(|x| x.0 == *m) {
            line += &format!("\n§b{name}§r: {what}");
        }
    }
    let _ = player.tell(host, Text::literal(line));
}

/// Takes `player` out of the vault `dimension`, back to where they came from.
fn go_home(host: &mut dyn ServerHost, player: PlayerRef, dimension: &str) {
    let uuid = player.uuid();
    let run = find(host, dimension);
    let member = run.as_ref().and_then(|r| r.members.iter().find(|m| m.player == uuid)).cloned();
    let (to, at) = match (member, run) {
        (Some(m), _) => (m.dimension, m.at),
        (None, Some(r)) => (r.dimension.clone(), home_of(&r)),
        // Not a vault kept here: the world's own spawn height is as good as any.
        (None, None) => ("minecraft:overworld".to_owned(), [0.5, 100.0, 0.5]),
    };
    if player.entity().teleport_to_level(host, &to, at, None) {
        change(host, dimension, |r| {
            if let Some(m) = r.members.iter_mut().find(|m| m.player == uuid) {
                m.inside = false;
            }
        });
    }
}

fn home_of(run: &Run) -> [f64; 3] {
    standing(run.cells.first().copied().unwrap_or([0, 100, 0]))
}

/// What a second does to a run, before its players are looked at: pure, for the tests.
fn count_down(run: &mut Run, present: bool, left_start: bool) {
    if let Some(d) = run.door.as_mut() {
        *d = (*d - 1).max(0);
    }
    if left_start && !run.started {
        run.started = true;
        run.door = Some(0);
    }
    // Nobody online in it, its time stands still.
    if present && (run.started || run.phase == Phase::Won) {
        run.left -= 1;
    }
    if run.left <= 0 && matches!(run.phase, Phase::Running | Phase::Boss) {
        run.phase = Phase::Over;
    }
}

fn clock(seconds: i32) -> String {
    let s = seconds.max(0);
    format!("{}:{:02}", s / 60, s % 60)
}

fn second(host: &mut dyn ServerHost, tick: u64) {
    let Some(ids) = store(host, |s| (s.runs.iter().map(|r| r.vault.id()).collect::<Vec<_>>(), false)) else { return };
    for id in ids {
        step(host, &id, tick);
    }
}

fn step(host: &mut dyn ServerHost, id: &str, tick: u64) {
    // After a restart its level opens again as it was saved.
    if !host.runtime_levels().is_open(id) {
        if let Some(run) = find(host, id) {
            let _ = host.runtime_levels().open(id, level_of(&run.vault));
        }
        return;
    }
    let here = inside(host, id);
    let places: Vec<(PlayerRef, [f64; 3])> = here.iter().filter_map(|p| Some((*p, p.entity().position(host)?))).collect();
    let online: Vec<u128> = host.players().server_players().into_iter().map(PlayerRef::uuid).collect();
    let present: Vec<u128> = here.iter().map(|p| p.uuid()).collect();
    let left_start = places.iter().any(|(_, at)| at[2] > rooms::START_END_Z);
    let stepped = store(host, |s| {
        let Some(r) = s.runs.iter_mut().find(|r| r.vault.id() == id) else { return (None, false) };
        let before = r.clone();
        for p in &present {
            if !r.members.iter().any(|m| m.player == *p) {
                let (dimension, at) = (r.dimension.clone(), home_of(r));
                r.members.push(Member { player: *p, inside: true, dimension, at, since: tick });
                r.door.get_or_insert(DOOR);
            }
        }
        for m in &mut r.members {
            // Online and elsewhere a while after going in: they died or were taken out.
            let gone = online.contains(&m.player) && !present.contains(&m.player);
            if m.inside && gone && tick.saturating_sub(m.since) > 100 {
                m.inside = false;
            }
        }
        count_down(r, !present.is_empty(), left_start);
        let saved = (before.phase, before.started, before.members.len()) != (r.phase, r.started, r.members.len())
            || before.members.iter().zip(&r.members).any(|(a, b)| a.inside != b.inside)
            || (before.left != r.left && r.left % 5 == 0);
        (Some((before, r.clone())), saved)
    })
    .flatten();
    let Some((before, run)) = stepped else { return };
    if before.door != Some(0) && run.door == Some(0) {
        close_portal(host, &run);
    }
    if run.started && !before.started {
        tell_all(host, id, &format!("§dGood luck!§r {} on the clock.", clock(run.total)));
    }
    show_bar(host, &run, &here);
    for m in &run.modifiers {
        let effect = match m {
            Modifier::Swift => "minecraft:speed",
            Modifier::Slowed => "minecraft:slowness",
            Modifier::Hasty => "minecraft:haste",
            Modifier::Weakened => "minecraft:weakness",
            _ => continue,
        };
        if let Some(key) = host.effect_key(effect) {
            for p in &here {
                LivingRef::new(p.entity()).add_effect(host, &ActiveEffect::new(key, 260, 0, true, false, true));
            }
        }
    }
    if run.started && run.total - run.left > 15 && matches!(run.phase, Phase::Running | Phase::Boss) {
        let cap = (5 + run.power as usize / 10).min(12);
        let cap = if run.modifiers.contains(&Modifier::Furious) { cap * 3 / 2 } else { cap };
        for (p, at) in &places {
            if let Some(level) = p.level(host)
                && p.is_spectator(host) != Some(true)
            {
                spawn_by(host, level, *at, &run, &Crowd { least: 10, most: 18, cap });
            }
        }
    }
    if run.phase == Phase::Won && run.left <= 0 {
        for p in &here {
            go_home(host, *p, id);
        }
    }
    if run.phase == Phase::Over {
        if before.phase != Phase::Over {
            tell_all(host, id, "§cTime has run out!");
        }
        for p in &here {
            // Creative players and spectators don't die of it: they go home, as does anyone
            // still standing some seconds later.
            if run.left < -5 || p.has_infinite_materials(host) == Some(true) || p.is_spectator(host) == Some(true) {
                go_home(host, *p, id);
            } else {
                let _ = p.entity().hurt(host, "minecraft:generic_kill", f32::MAX, None, None);
            }
        }
    }
    if !run.members.is_empty() && run.members.iter().all(|m| !m.inside) && here.is_empty() {
        finish(host, &run);
    }
}

fn close_portal(host: &mut dyn ServerHost, run: &Run) {
    let level = crate::levels_played(host).into_iter().find(|l| l.dimension_id() == run.dimension);
    if let (Some(level), Some(cell)) = (level, run.cells.first()) {
        // Where no one is near to see it, it goes when next stepped into (`enter`).
        if crate::is_loaded_at(host, level, *cell) {
            portal::take_down(host, level, *cell);
        }
    }
}

/// Everyone has left: the portal goes, and the vault's level with all in it.
fn finish(host: &mut dyn ServerHost, run: &Run) {
    let id = run.vault.id();
    if let Err(RuntimeLevelError::PlayersInside | RuntimeLevelError::AlreadyOpen | RuntimeLevelError::Removing) =
        host.runtime_levels().delete(&id)
    {
        // Asked again next second.
        return;
    }
    close_portal(host, run);
    store(host, |s| {
        s.runs.retain(|r| r.vault != run.vault);
        ((), true)
    });
    if let Some(bar) = BARS.lock().ok().and_then(|mut b| b.remove(&run.vault.number)) {
        bar.remove(host);
    }
}

fn show_bar(host: &mut dyn ServerHost, run: &Run, here: &[PlayerRef]) {
    let known = BARS.lock().ok().and_then(|b| b.get(&run.vault.number).copied());
    let bar = match known {
        Some(bar) => bar,
        None => {
            let id = format!("kappa_tech:vault_{}", run.vault.number);
            let Some(bar) = host.create_boss_bar(&id, Text::literal("The Vault")).ok().flatten() else { return };
            bar.set_color(host, BossBarColor::Purple);
            bar.set_max(host, run.total);
            if let Ok(mut bars) = BARS.lock() {
                bars.insert(run.vault.number, bar);
            }
            bar
        }
    };
    let goal = match run.phase {
        Phase::Running => format!("Obelisks {}/{OBELISKS}", run.lit),
        Phase::Boss => "Beat the guardian".to_owned(),
        Phase::Won => "Beaten! Loot the crate".to_owned(),
        Phase::Over => "Out of time".to_owned(),
    };
    let _ = bar.set_name(host, Text::literal(format!("The Vault  {}  {goal}", clock(run.left))));
    bar.set_value(host, run.left.clamp(0, run.total));
    if run.left <= 60 {
        bar.set_color(host, BossBarColor::Red);
    }
    for p in here {
        bar.add_player(host, *p);
    }
    for m in run.members.iter().filter(|m| !m.inside) {
        if let Some(p) = host.player(m.player) {
            bar.remove_player(host, p);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run() -> Run {
        Run {
            vault: Vault::new(3, 12, 77),
            power: 12,
            modifiers: vec![Modifier::Swift, Modifier::Furious],
            dimension: "minecraft:overworld".into(),
            cells: vec![[1, 64, -2], [2, 64, -2]],
            door: None,
            started: false,
            total: 1500,
            left: 1500,
            lit: 1,
            phase: Phase::Running,
            members: vec![Member { player: 0xabc, inside: true, dimension: "minecraft:the_nether".into(), at: [1.5, 64.0, -2.25], since: 0 }],
        }
    }

    #[test]
    fn a_restart_keeps_vaults_altars_and_hunters() {
        let mut s = State { next: 9, ..State::default() };
        s.hunters.insert(0xabc, Hunter { won: 4, crystals: 6 });
        let asks = Asks { player: 0xabc, needs: vec![("minecraft:dirt".into(), 12, 3), ("minecraft:coal".into(), 8, 8)], infusing: 20 };
        s.altars.insert(("minecraft:overworld".into(), [1, -60, 7]), asks);
        s.runs.push(run());
        s.runs.push(Run { door: Some(0), started: true, modifiers: Vec::new(), members: Vec::new(), phase: Phase::Boss, ..run() });
        assert_eq!(State::decode(&s.encode()), s);
        // Lines it can't read are passed over.
        assert_eq!(State::decode("what\nvault\tnot one\nmember\tzz\n"), State::default());
    }

    #[test]
    fn the_clock_starts_past_the_start_room_and_stands_still_alone() {
        let mut r = run();
        count_down(&mut r, true, false);
        assert_eq!((r.left, r.door, r.started), (1500, None, false));
        r.door = Some(DOOR);
        count_down(&mut r, true, false);
        assert_eq!((r.left, r.door), (1500, Some(59)));
        // Leaving the start room starts it, and shuts the portal.
        count_down(&mut r, true, true);
        assert_eq!((r.left, r.door, r.started), (1499, Some(0), true));
        count_down(&mut r, false, false);
        assert_eq!(r.left, 1499);
    }

    #[test]
    fn out_of_time_is_the_end_unless_it_is_won() {
        let mut r = Run { started: true, left: 1, ..run() };
        count_down(&mut r, true, true);
        assert_eq!(r.phase, Phase::Over);
        let mut r = Run { started: true, left: 1, phase: Phase::Won, ..run() };
        count_down(&mut r, true, true);
        assert_eq!((r.phase, r.left), (Phase::Won, 0));
    }

    #[test]
    fn modifiers_never_undo_each_other() {
        for i in 0..500 {
            let m = roll_modifiers(mix(5, i));
            assert!(m.len() <= 3);
            assert!(!(m.contains(&Modifier::Extended) && m.contains(&Modifier::Hurried)));
            assert!(!(m.contains(&Modifier::Swift) && m.contains(&Modifier::Slowed)));
            assert!((1..m.len()).all(|n| !m[..n].contains(&m[n])));
        }
    }

    #[test]
    fn times_read_as_a_clock() {
        assert_eq!((clock(1500), clock(61), clock(-3)), ("25:00".into(), "1:01".into(), "0:00".into()));
    }
}
