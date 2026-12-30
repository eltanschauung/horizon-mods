//! The Faith Altar and Faith Energy (☆E).
//!
//! The altar is Touhou Little Maid's altar multiblock, built from Touhou Items' blocks of
//! Mountain of Faith in an 8 by 8 square:
//!
//! - six posts, two on each side that has no torii: each two of Arcadian Dream's **Onbashira
//!   Pillar** with its **Onbashira** on top;
//! - a torii of **Onbashira** across the back: two legs of three, a beam over them six wide, two
//!   short posts on the beam and a top beam six wide.
//!
//! As Little Maid forms its altar with the Hakurei Gohei, a right-click on any of the altar's
//! Onbashira with Touhou Items' **Hakurei Gohei** forms it and makes it the clicker's. It is
//! the hub of faith, not a crafting altar. Formed altars are kept in the world's
//! `kappa_tech/faith_altars.tsv`.
//!
//! **One pool a player.** All of a player's altars share one pool of ☆E, kept with their other
//! energies (`energies.rs`). It holds [`POOL_CAP`], and [`SHRINE_ROOM`] more for each of their
//! Faith Shrines within reach of an altar of theirs ([`pool_cap`]). Whoever has more from before
//! there was a cap sneaks and right-clicks their altar (or shrine) with an empty hand: each whole
//! [`REFUND_EACH`] over it becomes a Faith Energy Point ([`refund`]). The base rate, 1 ☆E a minute (worth about 400 FE;
//! nothing turns ☆E into FE), does not stack: a second altar adds nothing, and is only there to
//! gather instead when the first isn't loaded. What is built round an altar later adds to the
//! rate, and those additions do stack ([`bonus`]).
//!
//! **Sending.** Right-click your altar with an empty hand for its screen (`altar_screen`, styled
//! like Yukari Gaps'): your faith, and the players online as tiles, by name only (never where
//! they are). Pick one, set 1 to 50 ☆E every 5 ticks, and Send: it goes from your pool to theirs until you
//! Stop, leave, or run dry.
//!
//! **The Faith Shrine block** (Little Maid's shrine model in Touhou Items' textures) is `shrine_net`'s.
//! It is crafted with a **Faith Energy Point** ([`FAITH_POINT`]): a Max Doll Point used on your altar (or on a
//! shrine), for 100 ☆E.
//!
//! **Build guide.** The altar is also a structure file, `kappa_faith_altar.nbt`, which the client
//! writes into Horizonmatica's `schematics/` folder when it joins a world; the Kappa Guide's
//! "[Show the altar]" runs `/hm load kappa_faith_altar` to show it as ghost blocks.
//!
//! **Light on the server.** Each second the altars' owners are counted (one chunk lookup an
//! altar); frames are checked only when a minute is up. The pools are written to disk at most
//! every few seconds, the altars only when one is formed or broken.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{LazyLock, Mutex};

use mod_api::{Compound, ItemStack, LevelRef, MenuReplace, ServerHost, SoundSource, Tag, Text};

use crate::energies;

pub const SHRINE: &str = "kappa_tech:faith_shrine";
pub const FAITH_POINT: &str = "kappa_tech:faith_point";
pub const MAX_DOLL_POINT: &str = "thkaguyamod:max_doll_point";
/// The posts: two Onbashira Pillars and an Onbashira on top, from Arcadian Dream.
pub const POST: &str = "arcadiandream:onbashira_pillar";
pub const POST_TOP: &str = "arcadiandream:onbashira";
pub const TORII: &str = "thkaguyamod:onbashira_pillar";
/// What forms an altar, as in Little Maid.
pub const GOHEI: &str = "thkaguyamod:hakurei_gohei";
/// How Faith Energy is written.
pub const UNIT: &str = "☆E";
/// What a player's altars gather each minute between them, with nothing built round them yet.
pub const BASE_PER_MINUTE: u64 = 1;
/// What a player's pool holds.
pub const POOL_CAP: u64 = 100_000;
/// How much more it holds for each Faith Shrine near one of their altars.
pub const SHRINE_ROOM: u64 = 300;
/// How much ☆E over the cap comes back as one Faith Energy Point.
pub const REFUND_EACH: u64 = 1_000;
/// The most points one click gives: an inventory of them.
const REFUND_MOST: u64 = 36 * POINT_STACK;
const POINT_STACK: u64 = 16;
/// What one ☆E is worth in FE, for comparison only: it never becomes FE.
pub const FE_WORTH: u64 = 400;
/// The slowest and fastest sending: ☆E every 5 ticks.
pub const SEND_RATE: (u64, u64) = (1, 50);
/// The altar's schematic, for Horizonmatica.
pub const SCHEMATIC: &str = "kappa_faith_altar.nbt";
const SCHEMATIC_BYTES: &[u8] = crate::altar_schematic::BYTES;

/// The frame, as Little Maid's `altar_north` lays it out in an 8 by 8 square: x across, y up, z
/// back to front (the torii at z 7).
pub fn frame() -> Vec<([i32; 3], &'static str)> {
    let mut out = Vec::new();
    for (x, z) in [(2, 0), (5, 0), (0, 2), (7, 2), (0, 5), (7, 5)] {
        for y in 0..2 {
            out.push(([x, y, z], POST));
        }
        out.push(([x, 2, z], POST_TOP));
    }
    for x in [2, 5] {
        for y in [0, 1, 2, 4] {
            out.push(([x, y, 7], TORII));
        }
    }
    for y in [3, 5] {
        for x in 1..=6 {
            out.push(([x, y, 7], TORII));
        }
    }
    out
}

/// `[x, z]` of the square turned `r` quarter turns.
fn turn([x, z]: [i32; 2], r: u8) -> [i32; 2] {
    match r % 4 {
        0 => [x, z],
        1 => [7 - z, x],
        2 => [7 - x, 7 - z],
        _ => [z, 7 - x],
    }
}

/// The frame's blocks in the world, for the square whose corner is `origin`, turned `r`.
pub fn cells(origin: [i32; 3], r: u8) -> impl Iterator<Item = ([i32; 3], &'static str)> {
    frame().into_iter().map(move |([x, y, z], block)| {
        let [tx, tz] = turn([x, z], r);
        ([origin[0] + tx, origin[1] + y, origin[2] + tz], block)
    })
}

/// Whether `at` (place → block id) holds the whole frame at `origin`, turned `r`.
pub fn whole(origin: [i32; 3], r: u8, at: &mut dyn FnMut([i32; 3]) -> Option<String>) -> bool {
    cells(origin, r).all(|(p, block)| at(p).as_deref() == Some(block))
}

/// The whole frame that the `block` at `pos` is part of, if any: its corner and turn.
pub fn find(pos: [i32; 3], block: &str, at: &mut dyn FnMut([i32; 3]) -> Option<String>) -> Option<([i32; 3], u8)> {
    let frame = frame();
    for r in 0..4 {
        for ([x, y, z], b) in &frame {
            if *b != block {
                continue;
            }
            let [tx, tz] = turn([*x, *z], r);
            let origin = [pos[0] - tx, pos[1] - y, pos[2] - tz];
            if whole(origin, r, at) {
                return Some((origin, r));
            }
        }
    }
    None
}

/// What is built round one altar adds to its owner's rate, and stacks across altars. Nothing
/// can be built round them yet.
pub fn bonus(_host: &dyn ServerHost, _level: LevelRef, _origin: [i32; 3]) -> u64 {
    0
}

/// A player's minute of faith from the bonuses of their working altars: the base once, if any
/// works, and every bonus on top.
pub fn per_minute(bonuses: &[u64]) -> u64 {
    if bonuses.is_empty() { 0 } else { BASE_PER_MINUTE + bonuses.iter().sum::<u64>() }
}

/// `1234567` as `1,234,567`.
pub fn grouped(n: u64) -> String {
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

// ---- The formed altars ----

/// A formed altar: whose it is, and where.
#[derive(Clone, Debug, PartialEq)]
pub struct Altar {
    pub owner: u128,
    pub dim: String,
    pub origin: [i32; 3],
    pub turn: u8,
}

impl Altar {
    fn has(&self, pos: [i32; 3], block: &str) -> bool {
        cells(self.origin, self.turn).any(|(p, b)| p == pos && b == block)
    }

    /// Whether `pos` is in its square, between the ground and the top beam.
    pub fn holds(&self, pos: [i32; 3]) -> bool {
        let [x, y, z] = [0, 1, 2].map(|i| pos[i] - self.origin[i]);
        (0..8).contains(&x) && (0..6).contains(&y) && (0..8).contains(&z)
    }

    /// The square's middle, whose chunk says whether the altar is loaded.
    fn middle(&self) -> [i32; 3] {
        [self.origin[0] + 4, self.origin[1], self.origin[2] + 4]
    }

    /// The square's four corners.
    fn corners(&self) -> [[i32; 3]; 4] {
        let [x, y, z] = self.origin;
        [[x, y, z], [x + 7, y, z], [x, y, z + 7], [x + 7, y, z + 7]]
    }
}

/// One line an altar: `owner dim x y z turn`, tab apart.
pub fn encode(altars: &[Altar]) -> String {
    altars
        .iter()
        .map(|a| format!("{:032x}\t{}\t{}\t{}\t{}\t{}\n", a.owner, a.dim, a.origin[0], a.origin[1], a.origin[2], a.turn))
        .collect()
}

pub fn decode(text: &str) -> Vec<Altar> {
    text.lines()
        .filter_map(|line| {
            let f: Vec<&str> = line.split('\t').collect();
            let [owner, dim, x, y, z, turn] = f.as_slice() else { return None };
            Some(Altar {
                owner: u128::from_str_radix(owner, 16).ok()?,
                dim: (*dim).to_owned(),
                origin: [x.parse().ok()?, y.parse().ok()?, z.parse().ok()?],
                turn: turn.parse::<u8>().ok()? % 4,
            })
        })
        .collect()
}

static ALTARS: LazyLock<Mutex<Option<(PathBuf, Vec<Altar>)>>> = LazyLock::new(Default::default);

/// Runs `f` on the open world's altars (loaded when another world's were), and writes them when
/// `f` says they changed.
fn with_altars<R>(host: &dyn ServerHost, f: impl FnOnce(&mut Vec<Altar>) -> (R, bool)) -> Option<R> {
    let path = crate::folder(host)?.join("faith_altars.tsv");
    let mut guard = ALTARS.lock().ok()?;
    if guard.as_ref().is_none_or(|(p, _)| *p != path) {
        *guard = Some((path.clone(), decode(&std::fs::read_to_string(&path).unwrap_or_default())));
    }
    let (_, altars) = guard.as_mut()?;
    let (result, changed) = f(altars);
    if changed {
        crate::write(&path, &encode(altars));
    }
    Some(result)
}

/// Seconds each player has gathered toward their next minute.
static SECONDS: LazyLock<Mutex<HashMap<u128, u32>>> = LazyLock::new(Default::default);
/// Who is sending ☆E to whom, and how much every 5 ticks.
static SENDS: LazyLock<Mutex<HashMap<u128, (u128, u64)>>> = LazyLock::new(Default::default);

/// Each second: each player with an altar loaded counts a second, and at sixty their working
/// altars (whole and loaded to every corner) gather the minute. Frames are only looked at then;
/// one found broken is forgotten.
pub fn tick(host: &mut dyn ServerHost) {
    refresh_viewers(host);
    let altars = with_altars(host, |a| (a.clone(), false)).unwrap_or_default();
    let mut owned: HashMap<u128, Vec<(LevelRef, Altar)>> = HashMap::new();
    for a in altars {
        let Some(level) = host.level(&a.dim) else { continue };
        if crate::is_loaded_at(host, level, a.middle()) {
            owned.entry(a.owner).or_default().push((level, a));
        }
    }
    if let Ok(mut s) = SECONDS.lock() {
        s.retain(|owner, _| owned.contains_key(owner));
    }
    for (owner, list) in owned {
        let minute = SECONDS.lock().is_ok_and(|mut s| {
            let n = s.entry(owner).or_insert(0);
            *n += 1;
            if *n >= 60 {
                *n = 0;
                true
            } else {
                false
            }
        });
        if !minute {
            continue;
        }
        let mut bonuses = Vec::new();
        let mut chime = None;
        let mut broken = Vec::new();
        for (level, a) in list {
            if !a.corners().iter().all(|c| crate::is_loaded_at(host, level, *c)) {
                continue;
            }
            if whole(a.origin, a.turn, &mut |q| crate::block_at(host, level, q)) {
                bonuses.push(bonus(host, level, a.origin));
                chime.get_or_insert((level, a.middle()));
            } else {
                broken.push(a);
            }
        }
        let gain = per_minute(&bonuses);
        if gain > 0 {
            let cap = pool_cap(host, owner);
            energies::add_faith(host, owner, gain, cap);
        }
        if let Some((level, pos)) = chime {
            let at = [f64::from(pos[0]), f64::from(pos[1]) + 1.0, f64::from(pos[2])];
            level.play_sound(host, "minecraft:block.amethyst_block.chime", at, SoundSource::Blocks, 0.6, 1.4);
        }
        if !broken.is_empty() {
            with_altars(host, |all| {
                all.retain(|a| !broken.contains(a));
                ((), true)
            });
            tell(host, owner, "A Faith Altar of yours is broken and has stopped: build it whole and form it again with the Hakurei Gohei.".to_owned());
        }
    }
}

/// Every 5 ticks: each sender's ☆E on its way. A sender who left or ran dry stops.
pub fn send_tick(host: &mut dyn ServerHost) {
    let sends: Vec<(u128, (u128, u64))> = SENDS.lock().map(|s| s.iter().map(|(k, v)| (*k, *v)).collect()).unwrap_or_default();
    for (from, (to, rate)) in sends {
        let online = host.player(from).is_some();
        let cap = pool_cap(host, to);
        let moved = if online { energies::move_faith(host, from, to, rate, cap) } else { 0 };
        if moved == 0 {
            if let Ok(mut s) = SENDS.lock() {
                s.remove(&from);
            }
            if online {
                let line = if energies::of(host, from).faith == 0 {
                    "Your faith ran out: sending stopped.".to_owned()
                } else {
                    format!("{} can't hold more faith: sending stopped.", name_of(host, to))
                };
                tell(host, from, line);
            }
        }
    }
}

fn tell(host: &mut dyn ServerHost, player: u128, line: String) {
    if let Some(p) = host.player(player) {
        let _ = p.tell(host, Text::literal(line));
    }
}

fn action_bar(host: &mut dyn ServerHost, player: u128, line: String) {
    if let Some(p) = host.player(player) {
        let _ = p.action_bar(host, Text::literal(line));
    }
}

pub fn name_of(host: &dyn ServerHost, player: u128) -> String {
    host.player(player).and_then(|p| p.name(host)).unwrap_or_else(|| "another player".to_owned())
}

/// A right-click on a block. On a formed altar's block: its owner gets the faith menu (with an
/// empty hand or the Gohei), anyone else its owner's name. On a whole, unformed altar with the
/// Hakurei Gohei: formed, the clicker's. On a Faith Shrine block: the clicker's faith menu.
pub fn click_block(host: &mut dyn ServerHost, click: &mod_api::BlockClick<'_>) -> Option<()> {
    let player = host.player(click.player)?;
    let level = player.level(host)?;
    let here = level.block(host, click.pos)?.id(host);
    let me = click.player;
    if here != POST && here != POST_TOP && here != TORII {
        return None;
    }
    let gohei = click.stack.is_some_and(|s| is_gohei(&s.item().id(host)));
    let point = click.stack.is_some_and(|s| s.item().id(host) == MAX_DOLL_POINT);
    if !gohei && !point && click.stack.is_some() {
        return None;
    }
    let dim = level.dimension_id().to_owned();
    let formed = with_altars(host, |all| (all.iter().find(|a| a.dim == dim && a.has(click.pos, &here)).cloned(), false)).flatten();
    if let Some(a) = formed {
        if crate::fresh_click(me) {
            if a.owner == me && point {
                make_point(host, me, click.hand, level, click.pos);
            } else if a.owner == me {
                let sneaks = click.stack.is_none() && player.is_secondary_use_active(host) == Some(true);
                if !(sneaks && refund(host, me)) {
                    open(host, me);
                }
            } else {
                let line = format!("Faith Altar of {}", name_of(host, a.owner));
                action_bar(host, me, line);
            }
        }
        return Some(());
    }
    if point {
        return None;
    }
    match find(click.pos, &here, &mut |q| crate::block_at(host, level, q)) {
        None if gohei => {
            if crate::fresh_click(me) {
                action_bar(host, me, "This Faith Altar isn't whole yet: see the Kappa Guide, chapter 11".to_owned());
            }
            Some(())
        }
        None => None,
        Some((origin, turn)) => {
            if crate::fresh_click(me) {
                form(host, me, level, dim, origin, turn);
            }
            Some(())
        }
    }
}

/// The Max Doll Point in `player`'s hand made a Faith Energy Point, for their faith.
pub fn make_point(host: &mut dyn ServerHost, player: u128, hand: mod_api::Hand, level: LevelRef, pos: [i32; 3]) {
    let cost = crate::shrine_net::POINT_COST;
    let have = energies::of(host, player).faith;
    if have < cost {
        action_bar(host, player, format!("A Faith Energy Point takes {cost} {UNIT}: you have {}", grouped(have)));
        return;
    }
    let Some(made) = crate::stack_of(host, FAITH_POINT) else { return };
    if !crate::take_from_hand(host, player, hand) || !energies::take_faith(host, player, cost) {
        return;
    }
    crate::drop_stack(host, level, pos, made);
    let at = pos.map(|v| f64::from(v) + 0.5);
    level.play_sound(host, "minecraft:block.amethyst_block.resonate", at, SoundSource::Blocks, 1.0, 1.3);
    action_bar(host, player, format!("A Faith Energy Point, for {cost} {UNIT}"));
}

/// What a pool holds with `shrines` near its altars.
fn cap_of(shrines: usize) -> u64 {
    POOL_CAP + SHRINE_ROOM * shrines as u64
}

/// How far `pos` is from the altar's square at most, in blocks along any way.
fn near_altar(a: &Altar, pos: [i32; 3]) -> bool {
    let size = [8, 6, 8];
    (0..3).all(|i| pos[i] >= a.origin[i] - crate::shrine_net::REACH && pos[i] < a.origin[i] + size[i] + crate::shrine_net::REACH)
}

/// How much ☆E `player`'s pool holds: more for each shrine of theirs near an altar of theirs.
pub fn pool_cap(host: &dyn ServerHost, player: u128) -> u64 {
    let altars = with_altars(host, |a| (a.iter().filter(|a| a.owner == player).cloned().collect::<Vec<_>>(), false)).unwrap_or_default();
    if altars.is_empty() {
        return POOL_CAP;
    }
    cap_of(crate::shrine_net::count(host, player, |dim, pos| altars.iter().any(|a| a.dim == dim && near_altar(a, pos))))
}

/// What `player` has over the cap given as Faith Energy Points; false when there is none to give.
pub fn refund(host: &mut dyn ServerHost, player: u128) -> bool {
    let cap = pool_cap(host, player);
    let (Some(p), Some(_)) = (host.player(player), crate::stack_of(host, FAITH_POINT)) else { return false };
    let points = energies::take_over(host, player, cap, REFUND_EACH, REFUND_MOST);
    if points == 0 {
        return false;
    }
    let mut left = points;
    while left > 0 {
        let n = left.min(POINT_STACK);
        let given = crate::stack_of(host, FAITH_POINT).is_some_and(|mut s| s.set_count(n as u32).is_ok() && p.give_stack(host, s).is_ok());
        if !given {
            break;
        }
        left -= n;
    }
    // What couldn't be given is faith still.
    if left > 0 {
        energies::add_faith(host, player, left * REFUND_EACH, u64::MAX);
    }
    if left == points {
        return false;
    }
    let got = points - left;
    action_bar(host, player, format!("{} {UNIT} over your cap: {got} Faith Energy Points", grouped(got * REFUND_EACH)));
    true
}

/// The owner of the formed altar whose square `pos` stands in, if any.
pub fn altar_round(host: &dyn ServerHost, dim: &str, pos: [i32; 3]) -> Option<u128> {
    with_altars(host, |all| (all.iter().find(|a| a.dim == dim && a.holds(pos)).map(|a| a.owner), false)).flatten()
}

/// Any gohei forms an altar: Touhou Items' and Little Maid's.
fn is_gohei(item: &str) -> bool {
    item == GOHEI || item.rsplit(':').next().is_some_and(|path| path.contains("gohei"))
}

fn form(host: &mut dyn ServerHost, me: u128, level: LevelRef, dim: String, origin: [i32; 3], turn: u8) {
    let altar = Altar { owner: me, dim, origin, turn };
    let middle = altar.middle();
    with_altars(host, |all| {
        all.push(altar);
        ((), true)
    });
    let at = [f64::from(middle[0]), f64::from(middle[1]) + 1.0, f64::from(middle[2])];
    level.play_sound(host, "minecraft:block.amethyst_block.resonate", at, SoundSource::Blocks, 1.0, 1.0);
    tell(
        host,
        me,
        format!("Faith Altar formed: it gathers {BASE_PER_MINUTE} {UNIT} a minute into your pool. Right-click it with an empty hand for your faith."),
    );
}

/// Blocks players placed, looked at on the next tick: the last block of a whole altar forms it.
static PLACED: Mutex<Vec<(u32, [i32; 3])>> = Mutex::new(Vec::new());

pub fn placed(placer: u32, pos: [i32; 3]) {
    if let Ok(mut p) = PLACED.lock()
        && p.len() < 256
    {
        p.push((placer, pos));
    }
}

pub fn placed_tick(host: &mut dyn ServerHost) {
    let placed = PLACED.lock().map(|mut p| std::mem::take(&mut *p)).unwrap_or_default();
    if placed.is_empty() {
        return;
    }
    let players = host.players().server_players();
    for (placer, pos) in placed {
        let Some(player) = players.iter().find(|p| p.entity().id() == placer) else { continue };
        let me = player.uuid();
        let Some(level) = player.level(host) else { continue };
        let Some(here) = crate::block_at(host, level, pos) else { continue };
        if here == SHRINE {
            let dim = level.dimension_id().to_owned();
            crate::shrine_net::placed(host, me, &dim, pos);
            continue;
        }
        if crate::faces::is_head(&here) {
            crate::faces::note_controller(host, pos);
            continue;
        }
        if let Some(tier) = crate::chests::Tier::of_block(&here) {
            crate::chests::placed(host, me, level, pos, tier);
            continue;
        }
        if here != POST && here != POST_TOP && here != TORII {
            continue;
        }
        let dim = level.dimension_id().to_owned();
        let formed = with_altars(host, |all| (all.iter().any(|a| a.dim == dim && a.has(pos, &here)), false)).unwrap_or(false);
        if formed {
            continue;
        }
        if let Some((origin, turn)) = find(pos, &here, &mut |q| crate::block_at(host, level, q)) {
            form(host, me, level, dim, origin, turn);
        }
    }
}

// ---- The faith menu: a chest menu of the old kind ----

/// The menu's rows, and its slots.
const MENU_ROWS: u8 = 3;
const FAITH_SLOT: usize = 0;
const STATUS_SLOT: usize = 4;
const HELP_SLOT: usize = 8;
const BACK_SLOT: usize = 9;
const HEADS: std::ops::RangeInclusive<usize> = 10..=16;
const ON_SLOT: usize = 17;
const DOWN_10_SLOT: usize = 18;
const DOWN_SLOT: usize = 19;
const RATE_SLOT: usize = 20;
const UP_SLOT: usize = 21;
const UP_10_SLOT: usize = 22;
const PICKED_SLOT: usize = 24;
const GO_SLOT: usize = 26;
/// Heads on one page.
pub const ROWS: usize = 7;

/// One player looking at the faith menu: its window, whom they picked, the rate they set, the page.
#[derive(Clone, Copy, Debug, Default)]
struct Viewer {
    window: i32,
    picked: Option<u128>,
    rate: u64,
    page: usize,
}

static VIEWERS: LazyLock<Mutex<HashMap<u128, Viewer>>> = LazyLock::new(Default::default);

/// The players `me` can send to: everyone else online, by name.
fn others(host: &dyn ServerHost, me: u128) -> Vec<(u128, String)> {
    let mut out: Vec<(u128, String)> = host
        .players()
        .server_players()
        .into_iter()
        .filter(|p| p.uuid() != me)
        .map(|p| (p.uuid(), p.name(host).unwrap_or_default()))
        .collect();
    out.sort_by(|a, b| a.1.to_lowercase().cmp(&b.1.to_lowercase()));
    out
}

/// What the menu shows, in words: faith, sending, the page's names.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct View {
    pub faith: u64,
    pub rate: u64,
    pub page: usize,
    pub pages: usize,
    pub picked: Option<String>,
    pub picked_row: Option<usize>,
    pub sending: Option<(u64, String)>,
    pub names: Vec<String>,
}

fn view_for(host: &dyn ServerHost, me: u128, v: &Viewer) -> View {
    let list = others(host, me);
    let pages = list.len().div_ceil(ROWS).max(1);
    let page = v.page.min(pages - 1);
    let shown = &list[(page * ROWS).min(list.len())..((page + 1) * ROWS).min(list.len())];
    let sending = SENDS.lock().ok().and_then(|s| s.get(&me).copied()).map(|(to, r)| (r, name_of(host, to)));
    View {
        faith: energies::of(host, me).faith,
        rate: v.rate,
        page,
        pages,
        picked: v.picked.and_then(|u| list.iter().find(|(o, _)| *o == u).map(|(_, n)| n.clone())),
        picked_row: shown.iter().position(|(u, _)| Some(*u) == v.picked),
        sending,
        names: shown.iter().map(|(_, n)| n.clone()).collect(),
    }
}

/// One shown item: `id`, `count` of it, named, with lore.
fn shown(host: &dyn ServerHost, id: &str, count: u32, name: &str, lore: &[String]) -> Option<ItemStack> {
    let mut stack = crate::stack_of(host, id)?;
    if count > 1 {
        let _ = stack.set_count(count);
    }
    let lore: Vec<Text> = lore.iter().map(|l| Text::literal(l.clone())).collect();
    let _ = stack.set_display(host, Some(&Text::literal(name.to_owned())), &lore);
    Some(stack)
}

/// A player's head, with their skin where the client finds it.
fn head(host: &dyn ServerHost, name: &str, picked: bool) -> Option<ItemStack> {
    let lore = if picked { vec!["§aPicked".to_owned()] } else { vec!["§7Click to pick".to_owned()] };
    let mut stack = shown(host, "minecraft:player_head", 1, &format!("§f{name}"), &lore)?;
    let mut profile = Compound::new();
    profile.insert("name".into(), Tag::String(name.into()));
    let mut patch = Compound::new();
    patch.insert("minecraft:profile".into(), Tag::Compound(profile));
    let _ = stack.set_components(patch);
    Some(stack)
}

/// The menu's slots, from what it shows.
fn items(host: &dyn ServerHost, v: &View) -> Vec<Option<ItemStack>> {
    let mut out: Vec<Option<ItemStack>> = vec![None; usize::from(MENU_ROWS) * 9];
    out[FAITH_SLOT] = shown(
        host,
        "minecraft:nether_star",
        1,
        &format!("§eYour faith: {} {UNIT}", grouped(v.faith)),
        &[
            format!("§7Your altars gather {BASE_PER_MINUTE} {UNIT} a minute between them"),
            format!("§8One {UNIT} is worth about {FE_WORTH} FE, but never becomes FE"),
        ],
    );
    out[STATUS_SLOT] = match &v.sending {
        Some((rate, name)) => shown(host, "minecraft:paper", 1, &format!("§aSending {rate} {UNIT} / 5 ticks to {name}"), &[]),
        None => shown(host, "minecraft:paper", 1, "§7Not sending", &[]),
    };
    out[HELP_SLOT] = shown(
        host,
        "minecraft:book",
        1,
        "§fSending faith",
        &[
            "§7Pick a player's head, set the rate,".to_owned(),
            "§7then Send. It goes until you Stop,".to_owned(),
            "§7leave, or run out. Names only.".to_owned(),
        ],
    );
    if v.page > 0 {
        out[BACK_SLOT] = shown(host, "minecraft:arrow", 1, &format!("§fPage {} of {}", v.page, v.pages), &[]);
    }
    if v.page + 1 < v.pages {
        out[ON_SLOT] = shown(host, "minecraft:arrow", 1, &format!("§fPage {} of {}", v.page + 2, v.pages), &[]);
    }
    if v.names.is_empty() {
        out[*HEADS.start() + 3] = shown(host, "minecraft:gray_stained_glass_pane", 1, "§7No one else is online", &[]);
    }
    for (i, name) in v.names.iter().enumerate() {
        out[HEADS.start() + i] = head(host, name, v.picked_row == Some(i));
    }
    out[DOWN_10_SLOT] = shown(host, "minecraft:red_stained_glass_pane", 10, "§c-10", &[]);
    out[DOWN_SLOT] = shown(host, "minecraft:red_stained_glass_pane", 1, "§c-1", &[]);
    out[RATE_SLOT] = shown(
        host,
        "minecraft:gold_nugget",
        v.rate.clamp(1, 64) as u32,
        &format!("§eRate: {} {UNIT} / 5 ticks", v.rate),
        &[format!("§7{} to {}", SEND_RATE.0, SEND_RATE.1)],
    );
    out[UP_SLOT] = shown(host, "minecraft:lime_stained_glass_pane", 1, "§a+1", &[]);
    out[UP_10_SLOT] = shown(host, "minecraft:lime_stained_glass_pane", 10, "§a+10", &[]);
    if let Some(name) = &v.picked {
        out[PICKED_SLOT] = head(host, name, true);
    }
    out[GO_SLOT] = if v.sending.is_some() {
        shown(host, "minecraft:red_wool", 1, "§cStop sending", &[])
    } else if let Some(name) = &v.picked {
        shown(host, "minecraft:lime_wool", 1, &format!("§aSend to {name}"), &[format!("§7{} {UNIT} every 5 ticks", v.rate)])
    } else {
        shown(host, "minecraft:gray_wool", 1, "§7Pick a player first", &[])
    };
    out
}

/// The screen's window: the altar's own screen, not a chest menu.
const SCREEN: i32 = -1;

/// What `me`'s altar screen shows.
fn screen_view(host: &dyn ServerHost, me: u128, v: &Viewer) -> crate::altar_screen::View {
    let players = others(host, me);
    let sending = SENDS.lock().ok().and_then(|s| s.get(&me).copied()).map(|(to, r)| (r, name_of(host, to)));
    crate::altar_screen::View {
        faith: energies::of(host, me).faith,
        cap: pool_cap(host, me),
        rate: v.rate,
        sending,
        picked: v.picked.filter(|p| players.iter().any(|(u, _)| u == p)),
        players,
    }
}

fn send_view(host: &mut dyn ServerHost, me: u128, v: &Viewer) -> bool {
    let bytes = crate::altar_screen::encode_view(&screen_view(host, me, v));
    let Some(p) = host.player(me) else { return false };
    p.send_payload(host, &mod_api::PayloadId(crate::altar_screen::VIEW_PAYLOAD.into()), mod_api::PayloadBytes(bytes)).is_ok()
}

/// Opens `player`'s faith screen.
fn open(host: &mut dyn ServerHost, player: u128) {
    let rate = SENDS.lock().ok().and_then(|s| s.get(&player).map(|(_, r)| *r)).unwrap_or(SEND_RATE.0);
    let v = Viewer { window: SCREEN, picked: None, rate, page: 0 };
    if send_view(host, player, &v)
        && let Ok(mut s) = VIEWERS.lock()
    {
        s.insert(player, v);
    }
}

/// The opened faith menu of the old kind (kept for a client without the screen).
#[allow(dead_code)]
fn open_menu(host: &mut dyn ServerHost, player: u128) {
    let rate = SENDS.lock().ok().and_then(|s| s.get(&player).map(|(_, r)| *r)).unwrap_or(SEND_RATE.0);
    let mut v = Viewer { window: 0, picked: None, rate, page: 0 };
    let slots = items(host, &view_for(host, player, &v));
    let Ok(Some(window)) = host.open_menu(player, MENU_ROWS, Text::literal("Faith Altar"), slots, MenuReplace::CloseFirst) else {
        return;
    };
    v.window = window;
    if let Ok(mut s) = VIEWERS.lock() {
        s.insert(player, v);
    }
}

/// Shows `player`'s open menu or screen again; forgets it when it isn't open.
fn refresh(host: &mut dyn ServerHost, player: u128) {
    let Some(v) = VIEWERS.lock().ok().and_then(|s| s.get(&player).copied()) else { return };
    let shown = if v.window == SCREEN {
        send_view(host, player, &v)
    } else {
        let slots = items(host, &view_for(host, player, &v));
        host.menu_set_items(player, v.window, slots).is_ok()
    };
    if !shown && let Ok(mut s) = VIEWERS.lock() {
        s.remove(&player);
    }
}

static ACTS: LazyLock<Mutex<Vec<(u128, crate::altar_screen::Act)>>> = LazyLock::new(Default::default);

/// From a client: a click on its altar screen, done on the next tick.
pub fn receive_act(player: u128, bytes: &[u8]) {
    if let Some(a) = crate::altar_screen::decode_act(bytes)
        && let Ok(mut acts) = ACTS.lock()
        && acts.len() < 256
    {
        acts.push((player, a));
    }
}

/// Each tick: the altar screens' clicks.
pub fn act_tick(host: &mut dyn ServerHost) {
    use crate::altar_screen::Act;
    let acts: Vec<(u128, Act)> = ACTS.lock().map(|mut a| std::mem::take(&mut *a)).unwrap_or_default();
    for (me, a) in acts {
        let Some(mut v) = VIEWERS.lock().ok().and_then(|s| s.get(&me).copied()).filter(|v| v.window == SCREEN) else { continue };
        match a {
            Act::Closed => {
                if let Ok(mut s) = VIEWERS.lock() {
                    s.remove(&me);
                }
                continue;
            }
            Act::Pick(u) => {
                if u != me && host.player(u).is_some() {
                    v.picked = Some(u);
                }
            }
            Act::Rate(r) => v.rate = r.clamp(SEND_RATE.0, SEND_RATE.1),
            Act::Go => {
                let sending = SENDS.lock().is_ok_and(|s| s.contains_key(&me));
                if sending {
                    if let Ok(mut s) = SENDS.lock() {
                        s.remove(&me);
                    }
                } else if let Some(to) = v.picked
                    && to != me
                    && host.player(to).is_some()
                    && let Some(rate) = send_rate(v.rate as i64)
                    && let Ok(mut s) = SENDS.lock()
                {
                    s.insert(me, (to, rate));
                }
            }
        }
        if let Ok(mut s) = VIEWERS.lock() {
            s.insert(me, v);
        }
        refresh(host, me);
    }
}

/// Each second: the open menus told the faith again.
fn refresh_viewers(host: &mut dyn ServerHost) {
    let viewers: Vec<u128> = VIEWERS.lock().map(|s| s.keys().copied().collect()).unwrap_or_default();
    for me in viewers {
        refresh(host, me);
    }
}

/// A click in a menu: ours when its window is the faith menu's.
pub fn menu_clicked(host: &mut dyn ServerHost, event: &mod_api::MenuClickedEvent) {
    let Some(mut v) = VIEWERS.lock().ok().and_then(|s| s.get(&event.uuid).copied()) else { return };
    if v.window != event.window || event.slot < 0 {
        return;
    }
    let me = event.uuid;
    let slot = event.slot as usize;
    let (low, high) = SEND_RATE;
    match slot {
        DOWN_SLOT => v.rate = v.rate.saturating_sub(1).max(low),
        UP_SLOT => v.rate = (v.rate + 1).min(high),
        DOWN_10_SLOT => v.rate = v.rate.saturating_sub(10).max(low),
        UP_10_SLOT => v.rate = (v.rate + 10).min(high),
        BACK_SLOT => v.page = v.page.saturating_sub(1),
        ON_SLOT => v.page += 1,
        GO_SLOT => {
            let sending = SENDS.lock().is_ok_and(|s| s.contains_key(&me));
            if sending {
                if let Ok(mut s) = SENDS.lock() {
                    s.remove(&me);
                }
            } else if let Some(to) = v.picked
                && to != me
                && host.player(to).is_some()
                && let Some(rate) = send_rate(v.rate as i64)
                && let Ok(mut s) = SENDS.lock()
            {
                s.insert(me, (to, rate));
            }
        }
        n if HEADS.contains(&n) => {
            let list = others(host, me);
            let pages = list.len().div_ceil(ROWS).max(1);
            let page = v.page.min(pages - 1);
            if let Some((u, _)) = list.get(page * ROWS + (n - HEADS.start())) {
                v.picked = Some(*u);
            }
        }
        _ => return,
    }
    if let Ok(mut s) = VIEWERS.lock() {
        s.insert(me, v);
    }
    refresh(host, me);
}

/// A menu closed: forgotten when it was the faith menu.
pub fn menu_closed(event: &mod_api::MenuClosedEvent) {
    if let Ok(mut s) = VIEWERS.lock()
        && s.get(&event.uuid).is_some_and(|v| v.window == event.window)
    {
        s.remove(&event.uuid);
    }
}

/// What a sending rate becomes: `None` outside 1 to 50.
pub fn send_rate(typed: i64) -> Option<u64> {
    u64::try_from(typed).ok().filter(|r| (SEND_RATE.0..=SEND_RATE.1).contains(r))
}

// ---- The client: the altar's schematic for Horizonmatica ----

static SCHEMATIC_WRITTEN: AtomicBool = AtomicBool::new(false);

/// The Gensokyo Portal's torii, for Horizonmatica: `/hm load gensokyo_portal`.
pub const PORTAL_SCHEMATIC: &str = "gensokyo_portal.nbt";

/// Once a game, on joining a world: the altar's and the Gensokyo Portal's schematics put in the
/// player's Horizonmatica `schematics/` folder, unless the same files are there.
pub fn client_tick(host: &mut dyn mod_api::ClientHost) {
    if SCHEMATIC_WRITTEN.load(Ordering::Relaxed) || host.camera().is_none() {
        return;
    }
    SCHEMATIC_WRITTEN.store(true, Ordering::Relaxed);
    let dir = host.instance_dir().join("schematics");
    for (name, bytes) in [(SCHEMATIC, SCHEMATIC_BYTES), (PORTAL_SCHEMATIC, crate::portal_schematic::BYTES)] {
        let path = dir.join(name);
        if std::fs::read(&path).ok().as_deref() != Some(bytes) {
            let _ = std::fs::create_dir_all(&dir);
            let _ = std::fs::write(&path, bytes);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn built(origin: [i32; 3], r: u8) -> HashMap<[i32; 3], String> {
        cells(origin, r).map(|(p, b)| (p, b.to_owned())).collect()
    }

    #[test]
    fn every_gohei_forms_it() {
        assert!(is_gohei(GOHEI));
        assert!(is_gohei("touhou_little_maid:hakurei_gohei"));
        assert!(!is_gohei("minecraft:stick"));
    }

    #[test]
    fn the_frame_is_little_maids_altar() {
        let f = frame();
        assert_eq!(f.iter().filter(|(_, b)| *b == POST).count(), 12);
        assert_eq!(f.iter().filter(|(_, b)| *b == POST_TOP).count(), 6);
        assert_eq!(f.iter().filter(|(_, b)| *b == TORII).count(), 20);
    }

    #[test]
    fn any_block_of_a_whole_altar_any_way_round_finds_it() {
        for r in 0..4 {
            let origin = [10, 64, -20];
            let world = built(origin, r);
            for (pos, block) in world.clone() {
                assert_eq!(find(pos, &block, &mut |q| world.get(&q).cloned()), Some((origin, r)), "turn {r} at {pos:?}");
            }
        }
    }

    #[test]
    fn one_block_missing_breaks_it() {
        let mut world = built([0, 0, 0], 0);
        world.remove(&[1, 5, 7]);
        assert!(!whole([0, 0, 0], 0, &mut |q| world.get(&q).cloned()));
        assert_eq!(find([0, 0, 2], POST, &mut |q| world.get(&q).cloned()), None);
    }

    #[test]
    fn altars_are_kept_as_written() {
        let a = vec![
            Altar { owner: u128::MAX - 5, dim: "minecraft:overworld".into(), origin: [-3, 70, 12], turn: 3 },
            Altar { owner: 7, dim: "minecraft:the_nether".into(), origin: [0, -4, 0], turn: 0 },
        ];
        assert_eq!(decode(&encode(&a)), a);
        let (p, b) = cells(a[0].origin, 3).next().unwrap();
        assert!(a[0].has(p, b));
        assert!(!a[0].has(p, if b == POST { TORII } else { POST }));
    }

    #[test]
    fn more_altars_dont_stack_but_their_bonuses_do() {
        assert_eq!(per_minute(&[]), 0);
        assert_eq!(per_minute(&[0]), 1);
        assert_eq!(per_minute(&[0, 0, 0]), 1);
        assert_eq!(per_minute(&[2, 3]), 6);
    }

    #[test]
    fn shrines_near_an_altar_make_room() {
        assert_eq!((cap_of(0), cap_of(1), cap_of(4)), (100_000, 100_300, 101_200));
        let a = Altar { owner: 7, dim: "minecraft:overworld".into(), origin: [0, 64, 0], turn: 0 };
        assert!(near_altar(&a, [4, 64, 4]) && near_altar(&a, [-50, 64, 57]));
        assert!(!near_altar(&a, [-51, 64, 0]) && !near_altar(&a, [0, 64, 58]) && !near_altar(&a, [0, 120, 0]));
    }

    #[test]
    fn sending_is_1_to_50() {
        assert_eq!(send_rate(0), None);
        assert_eq!(send_rate(1), Some(1));
        assert_eq!(send_rate(50), Some(50));
        assert_eq!(send_rate(51), None);
        assert_eq!(send_rate(-3), None);
    }

    #[test]
    fn faith_reads_well() {
        assert_eq!(grouped(0), "0");
        assert_eq!(grouped(1234567), "1,234,567");
    }

    #[test]
    fn the_schematic_is_the_frame() {
        // gzip, and a size of 8 by 6 by 8.
        assert_eq!(&SCHEMATIC_BYTES[..2], &[0x1f, 0x8b]);
        assert_eq!(frame().len(), 38);
    }
}
