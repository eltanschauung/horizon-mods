//! CoreProtect Horizon: block logging and rollback for servers, after CoreProtect (by Intelli),
//! written anew for Horizon with the author's permission.
//!
//! - Blocks players break and place, blocks explosions destroy, and what players put into and take
//!   out of containers are logged, in `coreprotect/log.txt` in the world's folder.
//! - `/co inspect` turns clicks into lookups; `/co lookup`, `/co rollback`, `/co restore` and
//!   `/co undo` take CoreProtect's parameters (`u: t: r: a: b: e:`), with `r:#sel` for an area
//!   picked with `/co sel` or `/co pos1`/`/co pos2`.
use mod_api::*;
use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{LazyLock, Mutex, MutexGuard};

mod log;
mod nbt;
mod params;

use log::{Action, Entry, Log};
use params::{ActionFilter, Params, Radius};

pub const MOD_ID: &str = "coreprotect_horizon";
/// Lines shown on a page of results.
const PAGE: usize = 7;
/// Changes a rollback or restore makes in one tick.
const PER_TICK: usize = 2000;
/// The user explosions are logged as.
const EXPLOSION: &str = "#explosion";
/// Where rollbacks reach when no radius is given, as CoreProtect's default.
const DEFAULT_RADIUS: i32 = 10;
/// The key the console's lookups and selection are kept under.
const CONSOLE: u128 = 0;
const COMMANDS: [&str; 3] = ["co", "core", "coreprotect"];

/// Set while this mod writes blocks itself, so its own writes are not logged again.
static WRITING: AtomicBool = AtomicBool::new(false);
static STATE: LazyLock<Mutex<State>> = LazyLock::new(|| Mutex::new(State::default()));

fn state() -> MutexGuard<'static, State> {
    STATE.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

fn now() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

/// Who or what is about to change a block, until the change is seen this tick.
struct Cause {
    user: String,
    action: Action,
    /// The block entity's data before the change, encoded.
    nbt: Option<String>,
}

#[derive(Clone, Default)]
struct Selection {
    dim: String,
    a: Option<[i32; 3]>,
    b: Option<[i32; 3]>,
}

impl Selection {
    fn bounds(&self) -> Option<([i32; 3], [i32; 3])> {
        let (a, b) = (self.a?, self.b?);
        Some(([a[0].min(b[0]), a[1].min(b[1]), a[2].min(b[2])], [a[0].max(b[0]), a[1].max(b[1]), a[2].max(b[2])]))
    }
}

/// A container a player has open: its slots when it was opened.
struct Open {
    dim: String,
    pos: [i32; 3],
    items: HashMap<i32, String>,
}

/// A rollback or restore under way.
struct Job {
    requester: u128,
    rollback: bool,
    ops: VecDeque<usize>,
    done: usize,
    missed: usize,
    touched: Vec<usize>,
}

#[derive(Default)]
struct State {
    log: Option<Log>,
    pending: HashMap<(String, [i32; 3]), Cause>,
    /// Blocks players broke this tick, and by whom: what goes with them (a torch on the block, a
    /// door's other half, the cane above) is theirs too.
    broken: HashMap<(String, [i32; 3]), String>,
    inspecting: HashSet<u128>,
    selecting: HashSet<u128>,
    selections: HashMap<u128, Selection>,
    pages: HashMap<u128, Vec<String>>,
    open: HashMap<u128, Open>,
    jobs: VecDeque<Job>,
    /// Each user's last rollback or restore: whether it rolled back, and what it changed.
    undo: HashMap<u128, (bool, Vec<usize>)>,
    /// The tick a player last got an inspector answer, so a click with both hands answers once.
    answered: HashMap<u128, u64>,
    /// The block each player last looked at with Satori, and how many of its changes they were told.
    looked: HashMap<u128, (String, [i32; 3], usize)>,
    ticks: u64,
}

impl State {
    fn ensure_log(&mut self, host: &dyn ServerHost) {
        if self.log.is_none()
            && let Some(dir) = host.world_dir()
        {
            self.log = Some(Log::open(&dir.join("coreprotect")));
        }
    }
}

fn is_air(state: &str) -> bool {
    matches!(params::block_of(state), "minecraft:air" | "minecraft:cave_air" | "minecraft:void_air")
}

fn block_pos(p: BlockPos) -> [i32; 3] {
    [p.x, p.y, p.z]
}

fn dimension_id(dimension: LevelDimension) -> String {
    dimension.key().id().to_owned()
}

fn player_name(host: &dyn ServerHost, uuid: u128) -> Option<String> {
    host.player(uuid)?.name(host)
}

fn block_entity_data(host: &dyn ServerHost, dimension: &str, pos: [i32; 3]) -> Option<Compound> {
    let level = host.level(dimension)?;
    host.block_entity(level, pos)?.data(host)
}

/// A container's slots: each slot's item, encoded, without its slot number.
fn slots(data: &Compound) -> HashMap<i32, String> {
    let mut out = HashMap::new();
    if let Some(Tag::List(items)) = data.get(&nbt::key("Items")) {
        for item in items {
            if let Tag::Compound(item) = item {
                let Some(slot) = nbt::int(item.get(&nbt::key("Slot"))) else { continue };
                let mut item = item.clone();
                item.remove(&nbt::key("Slot"));
                out.insert(slot as i32, nbt::encode(&item));
            }
        }
    }
    out
}

/// An item's id and count, from its encoded data.
fn item_of(encoded: &str) -> Option<(String, i64)> {
    let item = nbt::decode(encoded)?;
    let id = nbt::string(item.get(&nbt::key("id")))?;
    let count = nbt::int(item.get(&nbt::key("count"))).or_else(|| nbt::int(item.get(&nbt::key("Count")))).unwrap_or(1);
    Some((id, count))
}

/// What a container change did: items added (positive) or taken (negative), and which.
fn container_change(log: &Log, e: &Entry) -> (String, i64) {
    let old = item_of(log.text(e.old));
    let new = item_of(log.text(e.new));
    match (old, new) {
        (None, Some((id, n))) => (id, n),
        (Some((id, n)), None) => (id, -n),
        (Some((a, n)), Some((b, m))) if a == b => (a, m - n),
        (Some((_, n)), Some((b, _))) => (b, -n),
        (None, None) => (String::new(), 0),
    }
}

/// The block or item a change is about.
fn subject(log: &Log, e: &Entry) -> String {
    match e.action {
        Action::Break => params::block_of(log.text(e.old)).to_owned(),
        Action::Place => params::block_of(log.text(e.new)).to_owned(),
        Action::Container => container_change(log, e).0,
    }
}

fn describe(log: &Log, e: &Entry, now: u64, with_place: bool) -> String {
    let what = match e.action {
        Action::Break => format!("broke {}", subject(log, e)),
        Action::Place => format!("placed {}", subject(log, e)),
        Action::Container => {
            let (id, n) = container_change(log, e);
            if n >= 0 { format!("added {n} {id}") } else { format!("removed {} {id}", -n) }
        }
    };
    let rolled = if e.rolled { " (rolled back)" } else { "" };
    let place = if with_place {
        format!(" ({} {} {} {})", e.pos[0], e.pos[1], e.pos[2], e.dim_text(log))
    } else {
        String::new()
    };
    format!("{} ago - {} {what}{rolled}{place}", params::ago(now.saturating_sub(e.time)), log.text(e.user))
}

trait DimText {
    fn dim_text<'a>(&self, log: &'a Log) -> &'a str;
}

impl DimText for Entry {
    fn dim_text<'a>(&self, log: &'a Log) -> &'a str {
        let d = log.text(self.dim);
        d.strip_prefix("minecraft:").unwrap_or(d)
    }
}

/// Where a search is made from.
struct Origin {
    dim: Option<String>,
    at: Option<[f64; 3]>,
    selection: Option<Selection>,
}

fn matches(log: &Log, e: &Entry, p: &Params, radius: &Radius, origin: &Origin, since: Option<u64>) -> Result<bool, String> {
    if let Some(since) = since
        && e.time < since
    {
        return Ok(false);
    }
    let user = log.text(e.user);
    if !p.users.is_empty() && !p.users.iter().any(|u| u.eq_ignore_ascii_case(user)) {
        return Ok(false);
    }
    if p.excluded_users.iter().any(|u| u.eq_ignore_ascii_case(user)) {
        return Ok(false);
    }
    let dim = log.text(e.dim);
    match radius {
        Radius::Global => {}
        Radius::World => {
            if origin.dim.as_deref() != Some(dim) {
                return Ok(false);
            }
        }
        Radius::Blocks(r) => {
            let (Some(d), Some(at)) = (&origin.dim, origin.at) else {
                return Err("the console needs r:#global, or r:#sel with a selection".into());
            };
            let r = *r as f64;
            if d != dim || (0..3).any(|i| (e.pos[i] as f64 + 0.5 - at[i]).abs() > r + 0.5) {
                return Ok(false);
            }
        }
        Radius::Selection => {
            let Some((lo, hi)) = origin.selection.as_ref().and_then(Selection::bounds) else {
                return Err("select an area first: /co sel, then left and right click its corners (or /co pos1 and /co pos2)".into());
            };
            let sel_dim = origin.selection.as_ref().map(|s| s.dim.as_str()).unwrap_or("");
            if sel_dim != dim || (0..3).any(|i| e.pos[i] < lo[i] || e.pos[i] > hi[i]) {
                return Ok(false);
            }
        }
    }
    let ok = match p.action {
        ActionFilter::Any => true,
        ActionFilter::Block => e.action != Action::Container,
        ActionFilter::Broken => e.action == Action::Break,
        ActionFilter::Placed => e.action == Action::Place,
        ActionFilter::Container => e.action == Action::Container,
        ActionFilter::Added => e.action == Action::Container && container_change(log, e).1 > 0,
        ActionFilter::Removed => e.action == Action::Container && container_change(log, e).1 < 0,
        ActionFilter::Explosion => user == EXPLOSION,
    };
    if !ok {
        return Ok(false);
    }
    if !p.blocks.is_empty() || !p.excluded_blocks.is_empty() {
        let s = subject(log, e);
        if !p.blocks.is_empty() && !p.blocks.contains(&s) {
            return Ok(false);
        }
        if p.excluded_blocks.contains(&s) {
            return Ok(false);
        }
    }
    Ok(true)
}

/// The changes a search finds, oldest first.
fn search(log: &Log, p: &Params, radius: &Radius, origin: &Origin) -> Result<Vec<usize>, String> {
    let since = p.time.map(|t| now().saturating_sub(t));
    let mut out = Vec::new();
    for (i, e) in log.entries.iter().enumerate() {
        if matches(log, e, p, radius, origin, since)? {
            out.push(i);
        }
    }
    Ok(out)
}

fn page_lines(lines: &[String], page: usize) -> Vec<String> {
    let pages = lines.len().div_ceil(PAGE).max(1);
    let page = page.clamp(1, pages);
    let mut out = vec![format!("----- CoreProtect Horizon ----- page {page}/{pages}")];
    if lines.is_empty() {
        out.push("No changes found.".into());
    }
    out.extend(lines.iter().skip((page - 1) * PAGE).take(PAGE).cloned());
    if pages > 1 {
        out.push(format!("/co page <1-{pages}>"));
    }
    out
}

/// A block's changes, newest first, for the inspector.
fn history(st: &mut State, who: u128, dim: &str, pos: [i32; 3], containers: bool) -> Vec<String> {
    let Some(log) = &st.log else { return vec!["The log is not open yet.".into()] };
    let t = now();
    let mut lines = Vec::new();
    for e in log.entries.iter().rev() {
        if e.pos == pos && log.text(e.dim) == dim && (e.action == Action::Container) == containers {
            lines.push(describe(log, e, t, false));
        }
    }
    let head = format!("----- {} {} {} -----", pos[0], pos[1], pos[2]);
    let mut out = page_lines(&lines, 1);
    out[0] = head;
    st.pages.insert(who, lines);
    out
}

/// Alice Dolls' Satori asks here: her owner punched a block, `x.y.z` after this on their tags. They are
/// told all that is logged there, newest first, however old; punching it again goes on to older ones.
const LOOK_TAG: &str = "coreprotect_horizon.look.";
/// Changes told at a punch.
const LOOK_LINES: usize = 10;

fn look_pos(tag: &str) -> Option<[i32; 3]> {
    let mut parts = tag.strip_prefix(LOOK_TAG)?.split('.').map(|n| n.parse().ok());
    let pos = [parts.next()??, parts.next()??, parts.next()??];
    parts.next().is_none().then_some(pos)
}

/// Which lines come at this punch, of `all`, when `told` were told by the punches before: the first
/// and the one past the last. After the oldest it starts again.
fn look_span(all: usize, told: usize) -> (usize, usize) {
    let from = if told >= all { 0 } else { told };
    (from, (from + LOOK_LINES).min(all))
}

fn look(st: &mut State, who: u128, dim: &str, pos: [i32; 3]) -> Vec<String> {
    let Some(log) = &st.log else { return vec!["The log is not open yet.".into()] };
    let Some(dim_id) = log.id_of(dim) else { return vec!["Satori: nothing was ever logged here.".into()] };
    let t = now();
    let found: Vec<&Entry> = log.entries.iter().rev().filter(|e| e.pos == pos && e.dim == dim_id).collect();
    if found.is_empty() {
        return vec!["Satori: nothing was ever logged here.".into()];
    }
    let told = st.looked.get(&who).filter(|l| l.0 == dim && l.1 == pos).map_or(0, |l| l.2);
    let (from, to) = look_span(found.len(), told);
    let mut out = vec![format!("Satori: {} {} {}, changes {}-{to} of {}", pos[0], pos[1], pos[2], from + 1, found.len())];
    out.extend(found[from..to].iter().map(|e| describe(log, e, t, false)));
    if to < found.len() {
        out.push("Punch it again for older ones.".into());
    }
    st.looked.insert(who, (dim.to_owned(), pos, to));
    out
}

fn answer_looks(host: &mut dyn ServerHost) {
    for p in host.players().server_players() {
        let tags = p.entity().tags(host).unwrap_or_default();
        for tag in tags.iter().filter(|t| t.starts_with(LOOK_TAG)) {
            let _ = p.entity().remove_tag(host, tag);
            let (Some(pos), Some(dim)) = (look_pos(tag), p.dimension(host).map(|d| d.to_string())) else { continue };
            let lines = {
                let mut st = state();
                st.ensure_log(host);
                look(&mut st, p.uuid(), &dim, pos)
            };
            tell(host, p.uuid(), &lines);
        }
    }
}

fn tell(host: &mut dyn ServerHost, player: u128, lines: &[String]) {
    if let Some(p) = host.player(player) {
        for line in lines {
            let _ = p.tell(host, Text::literal(line.clone()));
        }
    }
}

fn reply(host: &mut dyn ServerHost, lines: &[String]) {
    for line in lines {
        let _ = host.commands().feedback(Text::literal(line.clone()));
    }
}

fn help() -> Vec<String> {
    [
        "----- CoreProtect Horizon -----",
        "/co inspect - click blocks to see who changed them",
        "/co lookup <params> - search the log; /co page <n>",
        "/co rollback <params> - undo changes (t: needed)",
        "/co restore <params> - put rolled back changes back",
        "/co undo - reverse your last rollback or restore",
        "/co near - changes within 5 blocks",
        "/co sel - click two corners (left, right); or /co pos1, /co pos2",
        "/co purge t:<time> - forget changes older than that",
        "Params: u:<users> t:<2h|3d> r:<blocks|#world|#global|#sel> a:<block|+block|-block|container|+container|-container|explosion> b:<blocks> e:<excluded>",
    ]
    .iter()
    .map(|s| s.to_string())
    .collect()
}

/// A rollback (or, `false`, restore) of `indices`, queued.
fn queue(st: &mut State, requester: u128, rollback: bool, mut indices: Vec<usize>) -> usize {
    if rollback {
        indices.reverse();
    }
    let n = indices.len();
    st.jobs.push_back(Job { requester, rollback, ops: indices.into(), done: 0, missed: 0, touched: Vec::new() });
    n
}

/// Puts a container slot back as `item` (encoded; empty for none).
fn set_slot(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], slot: i32, item: &str) -> bool {
    let Some(entity) = host.block_entity(level, pos) else { return false };
    let Some(data) = entity.data(host) else { return false };
    let mut list: Vec<Tag> = match data.get(&nbt::key("Items")) {
        Some(Tag::List(items)) => items.clone(),
        _ => Vec::new(),
    };
    list.retain(|t| !matches!(t, Tag::Compound(c) if nbt::int(c.get(&nbt::key("Slot"))) == Some(slot as i64)));
    if let Some(mut stack) = nbt::decode(item) {
        stack.insert(nbt::key("Slot"), Tag::Byte(slot as i8));
        list.push(Tag::Compound(stack));
    }
    let mut merge = Compound::new();
    merge.insert(nbt::key("Items"), Tag::List(list));
    entity.merge_data(host, merge).is_ok()
}

enum Applied {
    Done,
    Missed,
    Skipped,
}

fn apply(host: &mut dyn ServerHost, log: &Log, i: usize, rollback: bool) -> Applied {
    let Some(e) = log.entries.get(i) else { return Applied::Skipped };
    let Some(level) = host.level(log.text(e.dim)) else { return Applied::Missed };
    if !level.is_loaded(host, e.pos) {
        return Applied::Missed;
    }
    match e.action {
        Action::Break | Action::Place => {
            let target = log.text(if rollback { e.old } else { e.new });
            let Some(state) = host.block_state_id(target) else { return Applied::Skipped };
            if level.set_block(host, e.pos, state, BlockUpdateFlags::CLIENTS).is_err() {
                return Applied::Missed;
            }
            if rollback
                && e.action == Action::Break
                && e.nbt != 0
                && let Some(data) = nbt::decode(log.text(e.nbt))
                && let Some(entity) = host.block_entity(level, e.pos)
            {
                let _ = entity.replace_data(host, data);
            }
            Applied::Done
        }
        Action::Container => {
            let item = log.text(if rollback { e.old } else { e.new });
            if set_slot(host, level, e.pos, e.slot, item) { Applied::Done } else { Applied::Missed }
        }
    }
}

fn run_jobs(st: &mut State, host: &mut dyn ServerHost) {
    let mut budget = PER_TICK;
    let mut finished = Vec::new();
    WRITING.store(true, Ordering::SeqCst);
    while budget > 0 {
        let Some(job) = st.jobs.front_mut() else { break };
        let Some(log) = st.log.as_mut() else { break };
        while budget > 0 {
            let Some(i) = job.ops.pop_front() else { break };
            budget -= 1;
            match apply(host, log, i, job.rollback) {
                Applied::Done => {
                    log.set_rolled(i, job.rollback);
                    job.done += 1;
                    job.touched.push(i);
                }
                Applied::Missed => job.missed += 1,
                Applied::Skipped => {}
            }
        }
        if job.ops.is_empty() {
            if let Some(job) = st.jobs.pop_front() {
                finished.push(job);
            }
        } else {
            break;
        }
    }
    WRITING.store(false, Ordering::SeqCst);
    for job in finished {
        let what = if job.rollback { "Rollback" } else { "Restore" };
        let mut lines = vec![format!("{what} done: {} changes.", job.done)];
        if job.missed > 0 {
            lines.push(format!("{} were in chunks not loaded: run it again near them.", job.missed));
        }
        st.undo.insert(job.requester, (job.rollback, job.touched));
        if job.requester == CONSOLE {
            for line in &lines {
                println!("[{MOD_ID}] {line}");
            }
        } else {
            tell(host, job.requester, &lines);
        }
    }
}

#[derive(Default)]
struct Mod;

impl Mod {
    fn command(&self, host: &mut dyn ServerHost, who: u128, origin: Origin, permission: PermissionLevel, text: &str) -> Vec<String> {
        let words: Vec<&str> = text.split_whitespace().collect();
        let Some(&sub) = words.first() else { return help() };
        let rest = &words[1..];
        let mut st = state();
        st.ensure_log(host);
        if st.log.is_none() {
            return vec!["The log is not open: no world is loaded.".into()];
        }
        match sub.to_ascii_lowercase().as_str() {
            "help" | "?" => help(),
            "inspect" | "i" => {
                if who == CONSOLE {
                    return vec!["Only players can inspect.".into()];
                }
                if st.inspecting.remove(&who) {
                    vec!["Inspector off.".into()]
                } else {
                    st.selecting.remove(&who);
                    st.inspecting.insert(who);
                    vec!["Inspector on: left click a block for its history, right click for the block beside it or a container's items.".into()]
                }
            }
            "sel" | "select" | "wand" => {
                if who == CONSOLE {
                    return vec!["Only players can select.".into()];
                }
                if st.selecting.remove(&who) {
                    vec!["Selecting off.".into()]
                } else {
                    st.inspecting.remove(&who);
                    st.selecting.insert(who);
                    vec!["Selecting on: left click the first corner, right click the second; then use r:#sel.".into()]
                }
            }
            "pos1" | "pos2" => {
                let (Some(dim), Some(at)) = (origin.dim.clone(), origin.at) else {
                    return vec!["Only players can set corners.".into()];
                };
                let pos = [at[0].floor() as i32, at[1].floor() as i32, at[2].floor() as i32];
                set_corner(&mut st, who, &dim, pos, sub.eq_ignore_ascii_case("pos1"))
            }
            "page" | "p" => {
                let n = rest.first().and_then(|n| n.parse::<usize>().ok()).unwrap_or(1);
                match st.pages.get(&who) {
                    Some(lines) => page_lines(lines, n),
                    None => vec!["Nothing to page through: run a lookup first.".into()],
                }
            }
            "near" => self.lookup(&mut st, who, &origin, &["r:5"]),
            "lookup" | "l" => self.lookup(&mut st, who, &origin, rest),
            "rollback" | "rb" | "restore" | "rs" => {
                let rollback = matches!(sub.to_ascii_lowercase().as_str(), "rollback" | "rb");
                let p = match params::parse(rest) {
                    Ok(p) => p,
                    Err(e) => return vec![e],
                };
                if p.time.is_none() {
                    return vec!["Give a time, as t:2h or t:3d.".into()];
                }
                let radius = p.radius.clone().unwrap_or(if origin.at.is_some() { Radius::Blocks(DEFAULT_RADIUS) } else { Radius::Global });
                let Some(log) = &st.log else { return Vec::new() };
                let found = match search(log, &p, &radius, &origin) {
                    Ok(found) => found,
                    Err(e) => return vec![e],
                };
                let found: Vec<usize> = found.into_iter().filter(|&i| log.entries[i].rolled != rollback).collect();
                if found.is_empty() {
                    return vec![format!("Nothing to {}.", if rollback { "roll back" } else { "restore" })];
                }
                let n = queue(&mut st, who, rollback, found);
                vec![format!("{} {n} changes...", if rollback { "Rolling back" } else { "Restoring" })]
            }
            "undo" => {
                let Some((rolled, touched)) = st.undo.remove(&who) else {
                    return vec!["Nothing to undo.".into()];
                };
                // A rollback touched its changes newest first and a restore oldest first; a
                // restore must run oldest first, and `queue` turns a rollback's list around.
                let mut touched = touched;
                if rolled {
                    touched.reverse();
                }
                let n = queue(&mut st, who, !rolled, touched);
                vec![format!("Undoing: {} {n} changes...", if rolled { "restoring" } else { "rolling back" })]
            }
            "purge" => {
                if permission < PermissionLevel::Owners {
                    return vec!["Purging needs permission level 4 (or the console).".into()];
                }
                let p = match params::parse(rest) {
                    Ok(p) => p,
                    Err(e) => return vec![e],
                };
                let Some(t) = p.time else { return vec!["Give a time: /co purge t:30d forgets changes older than 30 days.".into()] };
                if !st.jobs.is_empty() {
                    return vec!["Wait for the rollback or restore under way to finish.".into()];
                }
                let gone = st.log.as_mut().map_or(0, |log| log.purge(now().saturating_sub(t)));
                st.undo.clear();
                st.pages.clear();
                vec![format!("Purged {gone} changes.")]
            }
            "status" => {
                let n = st.log.as_ref().map_or(0, |l| l.entries.len());
                vec![format!("CoreProtect Horizon {}: {n} changes logged.", env!("CARGO_PKG_VERSION"))]
            }
            _ => {
                let mut out = vec![format!("Unknown: /co {sub}")];
                out.extend(help());
                out
            }
        }
    }

    fn lookup(&self, st: &mut State, who: u128, origin: &Origin, words: &[&str]) -> Vec<String> {
        let p = match params::parse(words) {
            Ok(p) => p,
            Err(e) => return vec![e],
        };
        let radius = p.radius.clone().unwrap_or(Radius::Global);
        let Some(log) = &st.log else { return Vec::new() };
        let found = match search(log, &p, &radius, origin) {
            Ok(found) => found,
            Err(e) => return vec![e],
        };
        let t = now();
        let lines: Vec<String> = found.iter().rev().map(|&i| describe(log, &log.entries[i], t, true)).collect();
        let out = page_lines(&lines, 1);
        st.pages.insert(who, lines);
        out
    }
}

fn set_corner(st: &mut State, who: u128, dim: &str, pos: [i32; 3], first: bool) -> Vec<String> {
    let sel = st.selections.entry(who).or_default();
    if sel.dim != dim {
        *sel = Selection { dim: dim.to_owned(), ..Selection::default() };
    }
    if first {
        sel.a = Some(pos);
    } else {
        sel.b = Some(pos);
    }
    let mut out = vec![format!("Corner {} set at {} {} {}.", if first { 1 } else { 2 }, pos[0], pos[1], pos[2])];
    if let Some((lo, hi)) = sel.bounds() {
        let size: i64 = (0..3).map(|i| (hi[i] - lo[i] + 1) as i64).product();
        out.push(format!("Selected {size} blocks: use r:#sel."));
    }
    out
}

#[mod_api::horizon_mod]
impl Hooks for Mod {
    fn register_commands(&self, _host: &mut dyn ServerHost, event: &mut RegisterCommandsEvent<'_>) {
        for name in COMMANDS {
            event.commands.push(Command::op(&format!("{name} [args:text]"), 2));
        }
    }

    fn run_mod_command(&self, host: &mut dyn ServerHost, event: &mut RunModCommandEvent<'_>) -> Flow {
        let Some(first) = event.command.literals.first() else { return Flow::Continue };
        if !COMMANDS.contains(&first.trim_start_matches('/')) {
            return Flow::Continue;
        }
        let text = match event.command.argument("args") {
            Some(CommandArgumentValue::String(s)) => s.clone(),
            _ => String::new(),
        };
        let (who, origin, permission) = match event.source {
            CommandSource::Player { player, permission } => {
                let origin = Origin {
                    dim: player.dimension(host).map(|d| d.to_string()),
                    at: player.entity().position(host),
                    selection: state().selections.get(&player.uuid()).cloned(),
                };
                (player.uuid(), origin, *permission)
            }
            CommandSource::Console { permission } => {
                let origin = Origin { dim: None, at: None, selection: state().selections.get(&CONSOLE).cloned() };
                (CONSOLE, origin, *permission)
            }
            _ => {
                reply(host, &["CoreProtect Horizon takes commands from players and the console.".into()]);
                return Flow::Cancel;
            }
        };
        let lines = self.command(host, who, origin, permission, &text);
        reply(host, &lines);
        Flow::Cancel
    }

    fn left_click_block(&self, host: &mut dyn ServerHost, event: &mut LeftClickBlockEvent) -> Flow {
        let Some(player) = host.players().acting_player() else { return Flow::Continue };
        let who = player.uuid();
        let Some(dim) = player.dimension(host).map(|d| d.to_string()) else { return Flow::Continue };
        let mut st = state();
        if st.selecting.contains(&who) {
            let lines = set_corner(&mut st, who, &dim, event.pos, true);
            drop(st);
            tell(host, who, &lines);
            return Flow::Cancel;
        }
        if !st.inspecting.contains(&who) {
            return Flow::Continue;
        }
        st.ensure_log(host);
        let tick = st.ticks;
        if st.answered.insert(who, tick) == Some(tick) {
            return Flow::Cancel;
        }
        let lines = history(&mut st, who, &dim, event.pos, false);
        drop(st);
        tell(host, who, &lines);
        Flow::Cancel
    }

    fn right_click_block(&self, host: HostSide, event: &mut RightClickBlockEvent<'_>) -> Flow {
        let HostSide::Server(host) = host else { return Flow::Continue };
        let who = event.click.player;
        let dim = dimension_id(event.click.dimension);
        let pos = event.click.pos;
        let mut st = state();
        let selecting = st.selecting.contains(&who);
        if !selecting && !st.inspecting.contains(&who) {
            return Flow::Continue;
        }
        *event.cancellation_result = InteractionResult::SuccessServer;
        let tick = st.ticks;
        if st.answered.insert(who, tick) == Some(tick) {
            return Flow::Cancel;
        }
        let lines = if selecting {
            set_corner(&mut st, who, &dim, pos, false)
        } else {
            st.ensure_log(host);
            let has_items = st.log.as_ref().is_some_and(|log| {
                log.entries.iter().any(|e| e.action == Action::Container && e.pos == pos && log.text(e.dim) == dim)
            });
            if has_items {
                history(&mut st, who, &dim, pos, true)
            } else {
                let f = event.click.hit.face;
                history(&mut st, who, &dim, [pos[0] + f[0], pos[1] + f[1], pos[2] + f[2]], false)
            }
        };
        drop(st);
        tell(host, who, &lines);
        Flow::Cancel
    }

    fn break_block(&self, host: &mut dyn ServerHost, event: &mut BreakBlockEvent<'_>) -> Flow {
        let Some(player) = host.players().acting_player() else { return Flow::Continue };
        let who = player.uuid();
        {
            let st = state();
            if st.inspecting.contains(&who) || st.selecting.contains(&who) {
                return Flow::Cancel;
            }
        }
        let (Some(dim), Some(name)) = (player.dimension(host).map(|d| d.to_string()), player.name(host)) else {
            return Flow::Continue;
        };
        let nbt = block_entity_data(host, &dim, event.pos).map(|d| nbt::encode(&d));
        let mut st = state();
        st.ensure_log(host);
        st.pending.insert((dim, event.pos), Cause { user: name, action: Action::Break, nbt });
        Flow::Continue
    }

    fn entity_place(&self, host: &mut dyn ServerHost, event: &mut EntityPlaceEvent) -> Flow {
        let Some(placer) = event.placer else { return Flow::Continue };
        let Some(uuid) = placer.uuid(host) else { return Flow::Continue };
        let Some(player) = host.player(uuid) else { return Flow::Continue };
        let (Some(dim), Some(name)) = (player.dimension(host).map(|d| d.to_string()), player.name(host)) else {
            return Flow::Continue;
        };
        let positions: Vec<[i32; 3]> = match &event.placement {
            Placement::Single => vec![block_pos(event.pos)],
            Placement::Multi(all) => all.iter().map(|p| block_pos(p.pos)).collect(),
            _ => vec![block_pos(event.pos)],
        };
        let mut st = state();
        st.ensure_log(host);
        for pos in positions {
            st.pending.insert((dim.clone(), pos), Cause { user: name.clone(), action: Action::Place, nbt: None });
        }
        Flow::Continue
    }

    fn explosion_detonate(&self, host: &mut dyn ServerHost, event: &mut ExplosionDetonateEvent<'_>) {
        let dim = event.dimension.to_owned();
        let mut causes = Vec::with_capacity(event.blocks.len());
        for &pos in event.blocks.iter() {
            let nbt = block_entity_data(host, &dim, pos).map(|d| nbt::encode(&d));
            causes.push((pos, nbt));
        }
        let mut st = state();
        st.ensure_log(host);
        for (pos, nbt) in causes {
            st.pending.entry((dim.clone(), pos)).or_insert(Cause { user: EXPLOSION.into(), action: Action::Break, nbt });
        }
    }

    fn block_changed(&self, level: &dyn LevelHost, event: &mut BlockChangedEvent) {
        if WRITING.load(Ordering::SeqCst) || event.old == event.new {
            return;
        }
        let dim = dimension_id(event.dimension);
        let pos = block_pos(event.pos);
        let mut st = state();
        if st.log.is_none() {
            return;
        }
        let key = (dim.clone(), pos);
        let (Some(old), Some(new)) = (level.state_string(event.old), level.state_string(event.new)) else { return };
        let cause = match st.pending.remove(&key) {
            Some(cause) => cause,
            None => {
                // Something that went with a block a player broke this tick.
                if !is_air(&new) || is_air(&old) {
                    return;
                }
                let near = [[1, 0, 0], [-1, 0, 0], [0, 1, 0], [0, -1, 0], [0, 0, 1], [0, 0, -1]]
                    .iter()
                    .find_map(|d| st.broken.get(&(dim.clone(), [pos[0] + d[0], pos[1] + d[1], pos[2] + d[2]])).cloned());
                let Some(user) = near else { return };
                Cause { user, action: Action::Break, nbt: None }
            }
        };
        if cause.action == Action::Break && cause.user != EXPLOSION {
            st.broken.insert(key, cause.user.clone());
        }
        let Some(log) = st.log.as_mut() else { return };
        let entry = Entry {
            time: now(),
            user: log.intern(&cause.user),
            dim: log.intern(&dim),
            pos,
            action: cause.action,
            old: log.intern(&old),
            new: log.intern(&new),
            nbt: cause.nbt.as_deref().map_or(0, |n| log.intern(n)),
            slot: -1,
            rolled: false,
        };
        log.push(entry);
    }

    fn player_container_open(&self, host: &mut dyn ServerHost, event: &mut PlayerContainerOpenEvent<'_>) {
        let Some(pos) = event.pos else { return };
        let Some(data) = block_entity_data(host, event.dimension, pos) else { return };
        let items = slots(&data);
        state().open.insert(event.player, Open { dim: event.dimension.to_owned(), pos, items });
    }

    fn player_container_close(&self, host: &mut dyn ServerHost, event: &mut PlayerContainerCloseEvent<'_>) {
        let Some(open) = state().open.remove(&event.player) else { return };
        let Some(data) = block_entity_data(host, &open.dim, open.pos) else { return };
        let after = slots(&data);
        let Some(name) = player_name(host, event.player) else { return };
        let mut changed: Vec<i32> = open.items.keys().chain(after.keys()).copied().collect::<HashSet<_>>().into_iter().collect();
        changed.sort_unstable();
        let mut st = state();
        st.ensure_log(host);
        let Some(log) = st.log.as_mut() else { return };
        let t = now();
        for slot in changed {
            let before = open.items.get(&slot).map(String::as_str).unwrap_or("");
            let now_in = after.get(&slot).map(String::as_str).unwrap_or("");
            if before == now_in {
                continue;
            }
            let entry = Entry {
                time: t,
                user: log.intern(&name),
                dim: log.intern(&open.dim),
                pos: open.pos,
                action: Action::Container,
                old: log.intern(before),
                new: log.intern(now_in),
                nbt: 0,
                slot,
                rolled: false,
            };
            log.push(entry);
        }
    }

    fn server_tick(&self, host: &mut dyn ServerHost, event: &mut ServerTickEvent<'_>) {
        if !matches!(event.phase, ServerTickPhase::ServerTickEnd { .. }) {
            return;
        }
        answer_looks(host);
        let mut st = state();
        st.ticks += 1;
        st.ensure_log(host);
        st.pending.clear();
        st.broken.clear();
        if !st.jobs.is_empty() {
            run_jobs(&mut st, host);
        }
        if st.ticks % 100 == 0
            && let Some(log) = st.log.as_mut()
        {
            log.flush();
        }
    }

    fn server_stopping(&self, _host: &mut dyn ServerHost, _event: &mut ServerStoppingEvent) {
        let mut st = state();
        if let Some(log) = st.log.as_mut() {
            log.flush();
        }
    }

    fn server_stopped(&self, _host: &mut dyn ServerHost, _event: &mut ServerStoppedEvent) {
        let mut st = state();
        if let Some(log) = st.log.as_mut() {
            log.flush();
        }
        *st = State::default();
    }
}

#[cfg(test)]
mod look_tests {
    use super::*;

    #[test]
    fn satoris_punches_go_back_to_the_first_change() {
        assert_eq!(look_pos("coreprotect_horizon.look.-12.64.3"), Some([-12, 64, 3]));
        assert_eq!(look_pos("coreprotect_horizon.look.1.2"), None);
        assert_eq!(look_span(25, 0), (0, 10));
        assert_eq!(look_span(25, 10), (10, 20));
        assert_eq!(look_span(25, 20), (20, 25));
        assert_eq!(look_span(25, 25), (0, 10));
        let mut st = State { log: Some(Log::new()), ..State::default() };
        let log = st.log.as_mut().unwrap();
        let (user, dim, new) = (log.intern("Ann"), log.intern("minecraft:overworld"), log.intern("minecraft:stone"));
        for time in 1..=12 {
            log.push(Entry { time, user, dim, pos: [1, 2, 3], action: Action::Place, old: 0, new, nbt: 0, slot: 0, rolled: false });
        }
        let first = look(&mut st, 7, "minecraft:overworld", [1, 2, 3]);
        assert_eq!(first.len(), 12);
        let older = look(&mut st, 7, "minecraft:overworld", [1, 2, 3]);
        assert_eq!(older.len(), 3);
        assert!(older[0].contains("11-12 of 12"));
        assert_eq!(look(&mut st, 7, "minecraft:overworld", [9, 9, 9]).len(), 1);
    }
}
