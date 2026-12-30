//! The Faith Shrine: joins far sites' power and storage by Faith Energy.
//!
//! - One shrine stands inside a formed Faith Altar's square and is its **source**. Any number of
//!   its owner's other shrines, however far in the same dimension, join to it (never to each
//!   other).
//! - Each shrine links to Universal Controllers and Universal Connectors within [`REACH`] blocks,
//!   and to nothing else. All those linked to a source or to the shrines joined to it are one
//!   network: each uses the racks and the power of them all, as if its own (`faces.rs`).
//! - A joined shrine costs its owner's pool 1 ☆E every [`UPKEEP_SECONDS`]. Without it, it is cut off
//!   until there is some. Links beside the source itself are free.
//! - While its owner is online and pays, the chunks of the shrines, what they link to and those
//!   racks are kept loaded, at most [`MAX_CHUNKS`] a source.
//!
//! Only its owner (who set it down) opens its screen (`shrine_screen`). A Max Doll Point used on
//! a shrine or a Faith Altar becomes a Faith Energy Point for [`POINT_COST`] ☆E (`shrine.rs`).

use std::collections::{HashMap, HashSet};
use std::sync::{LazyLock, Mutex, OnceLock};

use mod_api::{LevelRef, ServerHost, Text, TicketController, TicketOwner};

use crate::energies;
use crate::shrine_screen::{Act, Kind, Tile, View};

pub const SHRINE: &str = crate::shrine::SHRINE;
/// How far a controller or connector may be from the shrine it links to.
pub const REACH: i32 = 50;
/// How long 1 ☆E keeps a joined shrine.
pub const UPKEEP_SECONDS: u64 = 120;
/// What making a Faith Energy Point costs.
pub const POINT_COST: u64 = 100;
/// The most controllers and connectors one shrine links to.
pub const MAX_HEADS: usize = 8;
/// The most chunks kept loaded for one source.
pub const MAX_CHUNKS: usize = 48;

type Pos = [i32; 3];

#[derive(Clone, Debug, PartialEq)]
pub struct Net {
    pub dim: String,
    pub pos: Pos,
    /// Who set it down; 0 for one from before shrines had owners.
    pub owner: u128,
    /// The source it is joined to.
    pub source: Option<Pos>,
    /// The controllers and connectors linked to it.
    pub heads: Vec<Pos>,
}

// ---- Kept in <world>/kappa_tech/faith_shrines.tsv ----

pub fn encode(nets: &[Net]) -> String {
    let mut out = String::new();
    for n in nets {
        let source = n.source.map_or_else(|| "-".to_owned(), |s| format!("{},{},{}", s[0], s[1], s[2]));
        out += &format!("N\t{}\t{}\t{}\t{}\t{:032x}\t{source}\n", n.dim, n.pos[0], n.pos[1], n.pos[2], n.owner);
        for h in &n.heads {
            out += &format!("H\t{}\t{}\t{}\n", h[0], h[1], h[2]);
        }
    }
    out
}

/// Also reads the old kind's shrines (`S`); their links straight to energy blocks (`L`) are gone.
pub fn decode(text: &str) -> Vec<Net> {
    let mut nets: Vec<Net> = Vec::new();
    for line in text.lines() {
        let f: Vec<&str> = line.split('\t').collect();
        let place = |i: usize| -> Option<Pos> {
            let n = |k: usize| f.get(i + k).and_then(|v| v.parse::<i32>().ok());
            Some([n(0)?, n(1)?, n(2)?])
        };
        match (f[0], f.len()) {
            ("N", 7) | ("S", 5) => {
                let Some(pos) = place(2) else { continue };
                let owner = f.get(5).and_then(|o| u128::from_str_radix(o, 16).ok()).unwrap_or(0);
                let source = f.get(6).and_then(|s| {
                    let v: Vec<i32> = s.split(',').filter_map(|v| v.parse().ok()).collect();
                    <Pos>::try_from(v).ok()
                });
                nets.push(Net { dim: f[1].to_owned(), pos, owner, source, heads: Vec::new() });
            }
            ("H", 4) => {
                if let (Some(net), Some(h)) = (nets.last_mut(), place(1)) {
                    net.heads.push(h);
                }
            }
            _ => {}
        }
    }
    nets
}

static NETS: LazyLock<Mutex<Option<(std::path::PathBuf, Vec<Net>)>>> = LazyLock::new(Default::default);

fn with_nets<R>(host: &dyn ServerHost, f: impl FnOnce(&mut Vec<Net>) -> (R, bool)) -> Option<R> {
    let path = crate::folder(host)?.join("faith_shrines.tsv");
    let mut guard = NETS.lock().ok()?;
    if guard.as_ref().is_none_or(|(p, _)| *p != path) {
        *guard = Some((path.clone(), decode(&std::fs::read_to_string(&path).unwrap_or_default())));
    }
    let (_, nets) = guard.as_mut()?;
    let (result, changed) = f(nets);
    if changed {
        crate::write(&path, &encode(nets));
    }
    Some(result)
}

/// How many of `owner`'s shrines stand where `near` (dimension, place) says.
pub fn count(host: &dyn ServerHost, owner: u128, near: impl Fn(&str, Pos) -> bool) -> usize {
    with_nets(host, |n| (n.iter().filter(|n| n.owner == owner && near(&n.dim, n.pos)).count(), false)).unwrap_or(0)
}

fn all(host: &dyn ServerHost) -> Vec<Net> {
    with_nets(host, |n| (n.clone(), false)).unwrap_or_default()
}

/// Whether a controller or connector at `head` is near enough a shrine at `pos`.
pub fn in_reach(pos: Pos, head: Pos) -> bool {
    (0..3).all(|i| (pos[i] - head[i]).abs() <= REACH)
}

fn is_shrine(host: &dyn ServerHost, level: LevelRef, pos: Pos) -> bool {
    crate::block_at(host, level, pos).as_deref() == Some(SHRINE)
}

/// Whether `net` is a source: inside a formed Faith Altar of its owner's.
fn is_source(host: &dyn ServerHost, net: &Net) -> bool {
    net.owner != 0 && crate::shrine::altar_round(host, &net.dim, net.pos) == Some(net.owner)
}

// ---- The live networks, found each second ----

/// A source and the shrines joined to it that work now, and all they link to.
#[derive(Clone, Debug, PartialEq)]
struct Web {
    dim: String,
    source: Pos,
    joined: Vec<Pos>,
    heads: Vec<Pos>,
}

static WEBS: Mutex<Vec<Web>> = Mutex::new(Vec::new());
/// Until which tick each joined shrine is paid for.
static PAID: LazyLock<Mutex<HashMap<(String, Pos), u64>>> = LazyLock::new(Default::default);

/// The other controllers and connectors on `pos`'s network.
pub fn shared(dimension: &str, pos: Pos) -> Vec<Pos> {
    let mut out: Vec<Pos> = Vec::new();
    if let Ok(webs) = WEBS.lock() {
        for w in webs.iter().filter(|w| w.dim == dimension && w.heads.contains(&pos)) {
            for h in &w.heads {
                if *h != pos && !out.contains(h) {
                    out.push(*h);
                }
            }
        }
    }
    out
}

/// Whether the shrine at `pos` is paid for at tick `now`, taking 1 ☆E from its owner when its time is up.
fn pay(host: &dyn ServerHost, net: &Net, now: u64) -> bool {
    let key = (net.dim.clone(), net.pos);
    let Ok(mut paid) = PAID.lock() else { return false };
    if paid.get(&key).is_some_and(|until| *until > now) {
        return true;
    }
    if !energies::take_faith(host, net.owner, 1) {
        paid.remove(&key);
        return false;
    }
    paid.insert(key, now + UPKEEP_SECONDS * 20);
    true
}

fn is_paid(net: &Net) -> bool {
    PAID.lock().is_ok_and(|p| p.get(&(net.dim.clone(), net.pos)).is_some_and(|until| *until > crate::ticks()))
}

pub fn tick(host: &mut dyn ServerHost) {
    act_tick(host);
    let now = crate::ticks();
    if now % 20 != 0 {
        return;
    }
    let nets = all(host);
    if nets.is_empty() {
        if let Ok(mut w) = WEBS.lock() {
            w.clear();
        }
        // The last one gone: what it kept loaded is let go.
        if HELD.lock().is_ok_and(|h| h.as_ref().is_some_and(|h| !h.is_empty())) {
            hold(host, &nets);
        }
        return;
    }
    let mut gone: Vec<(String, Pos)> = Vec::new();
    let mut webs = Vec::new();
    for net in &nets {
        let Some(level) = host.level(&net.dim) else { continue };
        if !crate::is_loaded_at(host, level, net.pos) {
            continue;
        }
        if !is_shrine(host, level, net.pos) {
            gone.push((net.dim.clone(), net.pos));
            continue;
        }
        if !is_source(host, net) {
            continue;
        }
        let mut web = Web { dim: net.dim.clone(), source: net.pos, joined: Vec::new(), heads: net.heads.clone() };
        for far in nets.iter().filter(|f| joins(f, net)) {
            // A shrine with nothing linked, or not loaded, costs nothing.
            if far.heads.is_empty() || !crate::is_loaded_at(host, level, far.pos) || !is_shrine(host, level, far.pos) {
                continue;
            }
            if !pay(host, far, now) {
                continue;
            }
            web.joined.push(far.pos);
            web.heads.extend(far.heads.iter().filter(|h| !net.heads.contains(h)));
        }
        webs.push(web);
    }
    if let Ok(mut w) = WEBS.lock() {
        *w = webs;
    }
    if !gone.is_empty() {
        with_nets(host, |all| {
            all.retain(|n| !gone.contains(&(n.dim.clone(), n.pos)));
            for n in all.iter_mut() {
                if n.source.is_some_and(|s| gone.contains(&(n.dim.clone(), s))) {
                    n.source = None;
                }
            }
            ((), true)
        });
    }
    if now % 100 == 0 {
        hold(host, &nets);
    }
    show_open(host);
}

/// Whether `far` is joined to `source`.
fn joins(far: &Net, source: &Net) -> bool {
    far.dim == source.dim && far.owner == source.owner && far.source == Some(source.pos) && far.pos != source.pos
}

// ---- The chunks kept loaded ----

static TICKETS: OnceLock<TicketController> = OnceLock::new();
/// The chunks held now; `None` until the ones a world was saved with are read back.
static HELD: Mutex<Option<HashSet<(String, [i32; 2])>>> = Mutex::new(None);
const TICKET_OWNER: TicketOwner = TicketOwner::Block([0, 0, 0]);

pub fn set_tickets(controller: TicketController) {
    let _ = TICKETS.set(controller);
}

/// Forgets what was held: another world is open.
pub fn world_closed() {
    if let Ok(mut h) = HELD.lock() {
        *h = None;
    }
    if let Ok(mut w) = WEBS.lock() {
        w.clear();
    }
    if let Ok(mut p) = PAID.lock() {
        p.clear();
    }
}

/// The chunks of `places`, each once, the first [`MAX_CHUNKS`].
fn chunks(places: impl IntoIterator<Item = Pos>) -> Vec<[i32; 2]> {
    let mut out: Vec<[i32; 2]> = Vec::new();
    for p in places {
        let c = [p[0] >> 4, p[2] >> 4];
        if out.len() < MAX_CHUNKS && !out.contains(&c) {
            out.push(c);
        }
    }
    out
}

/// Holds the chunks the networks need, and lets go of the rest.
fn hold(host: &mut dyn ServerHost, nets: &[Net]) {
    let Some(&controller) = TICKETS.get() else { return };
    let mut want: HashSet<(String, [i32; 2])> = HashSet::new();
    for net in nets {
        let far: Vec<&Net> = nets.iter().filter(|f| joins(f, net) && !f.heads.is_empty()).collect();
        let pays = energies::of(host, net.owner).faith > 0 || far.iter().any(|f| is_paid(f));
        if far.is_empty() || !pays || host.player(net.owner).is_none() || !is_source(host, net) {
            continue;
        }
        let Some(level) = host.level(&net.dim) else { continue };
        let mut places = vec![net.pos];
        places.extend(far.iter().map(|f| f.pos));
        let heads: Vec<Pos> = net.heads.iter().chain(far.iter().flat_map(|f| &f.heads)).copied().collect();
        places.extend(&heads);
        for h in heads {
            if crate::is_loaded_at(host, level, h) {
                places.extend(crate::faces::sources_of(host, level, h));
            }
        }
        want.extend(chunks(places).into_iter().map(|c| (net.dim.clone(), c)));
    }
    let held = HELD.lock().ok().and_then(|h| h.clone()).unwrap_or_else(|| {
        let dims: HashSet<&str> = nets.iter().map(|n| n.dim.as_str()).collect();
        let mut held = HashSet::new();
        for dim in dims {
            let saved = host.level(dim).and_then(|l| l.mod_forced_chunks(&*host, controller)).unwrap_or_default();
            held.extend(saved.into_iter().map(|(_, c, _)| (dim.to_owned(), c)));
        }
        held
    });
    for (on, list) in [(false, held.difference(&want)), (true, want.difference(&held))] {
        for (dim, c) in list {
            if let Some(chunk) = host.level(dim).and_then(|l| l.chunk_ref(&*host, *c)) {
                chunk.set_mod_forced(host, controller, TICKET_OWNER, on, false);
            }
        }
    }
    if let Ok(mut h) = HELD.lock() {
        *h = Some(want);
    }
}

// ---- Setting down, and the screen ----

/// A shrine set down by `owner`.
pub fn placed(host: &dyn ServerHost, owner: u128, dim: &str, pos: Pos) {
    with_nets(host, |all| {
        all.retain(|n| n.dim != dim || n.pos != pos);
        all.push(Net { dim: dim.to_owned(), pos, owner, source: None, heads: Vec::new() });
        ((), true)
    });
}

fn bar(host: &mut dyn ServerHost, player: u128, line: String) {
    if let Some(p) = host.player(player) {
        let _ = p.action_bar(host, Text::literal(line));
    }
}

/// Who has which shrine's screen open.
static VIEWERS: LazyLock<Mutex<HashMap<u128, (String, Pos)>>> = LazyLock::new(Default::default);
static ACTS: Mutex<Vec<(u128, Act)>> = Mutex::new(Vec::new());

/// A right-click on a shrine: its owner's screen. Some when it was handled.
pub fn click_block(host: &mut dyn ServerHost, click: &mod_api::BlockClick<'_>) -> Option<()> {
    let me = click.player;
    let player = host.player(me)?;
    let level = player.level(host)?;
    if !is_shrine(host, level, click.pos) {
        return None;
    }
    if player.is_secondary_use_active(host) == Some(true) && click.stack.is_some() {
        return None;
    }
    if !crate::fresh_click(me) {
        return Some(());
    }
    if click.stack.is_some_and(|s| s.item().id(host) == crate::shrine::MAX_DOLL_POINT) {
        crate::shrine::make_point(host, me, click.hand, level, click.pos);
        return Some(());
    }
    let dim = level.dimension_id().to_owned();
    let owner = with_nets(host, |all| match all.iter_mut().find(|n| n.dim == dim && n.pos == click.pos) {
        Some(n) if n.owner != 0 => (n.owner, false),
        Some(n) => {
            n.owner = me;
            (me, true)
        }
        None => {
            all.push(Net { dim: dim.clone(), pos: click.pos, owner: me, source: None, heads: Vec::new() });
            (me, true)
        }
    })?;
    if owner != me {
        let name = crate::shrine::name_of(host, owner);
        bar(host, me, format!("Faith Shrine of {name}"));
        return Some(());
    }
    if click.stack.is_none() && player.is_secondary_use_active(host) == Some(true) && crate::shrine::refund(host, me) {
        return Some(());
    }
    if let Ok(mut v) = VIEWERS.lock() {
        v.insert(me, (dim, click.pos));
    }
    show(host, me);
    Some(())
}

/// What the shrine at `pos`'s screen shows its owner.
fn view(host: &mut dyn ServerHost, me: u128, dim: &str, pos: Pos) -> Option<View> {
    let nets = all(host);
    let net = nets.iter().find(|n| n.dim == dim && n.pos == pos && n.owner == me)?;
    let level = host.level(dim)?;
    if !crate::is_loaded_at(host, level, pos) || !is_shrine(host, level, pos) {
        return None;
    }
    let source = is_source(host, net);
    let live = WEBS.lock().ok().map(|w| w.iter().filter(|w| w.dim == dim).cloned().collect::<Vec<_>>()).unwrap_or_default();
    let mut tiles: Vec<Tile> = Vec::new();
    for other in nets.iter().filter(|n| n.dim == dim && n.owner == me && n.pos != pos) {
        let theirs = is_source(host, other);
        if theirs == source {
            continue;
        }
        let (on, joined) = if source { (joins(other, net), other.pos) } else { (joins(net, other), pos) };
        let up = live.iter().any(|w| w.joined.contains(&joined));
        tiles.push(Tile { kind: Kind::Shrine, pos: other.pos, on, up });
    }
    for (head, block) in crate::faces::heads_near(host, level, pos, REACH) {
        let kind = if block == crate::faces::CONNECTOR { Kind::Connector } else { Kind::Controller };
        tiles.push(Tile { kind, pos: head, on: net.heads.contains(&head), up: true });
    }
    // Linked, but not loaded or gone: still there to unlink.
    for h in &net.heads {
        if !tiles.iter().any(|t| t.pos == *h) {
            tiles.push(Tile { kind: Kind::Controller, pos: *h, on: true, up: false });
        }
    }
    Some(View { pos, source, faith: energies::of(host, me).faith, cap: crate::shrine::pool_cap(host, me), upkeep: nets.iter().filter(|f| joins(f, net) && !f.heads.is_empty()).count() as u32, tiles })
}

fn show(host: &mut dyn ServerHost, me: u128) {
    let Some((dim, pos)) = VIEWERS.lock().ok().and_then(|v| v.get(&me).cloned()) else { return };
    let sent = match view(host, me, &dim, pos) {
        Some(v) => host.player(me).is_some_and(|p| {
            p.send_payload(
                host,
                &mod_api::PayloadId(crate::shrine_screen::VIEW_PAYLOAD.into()),
                mod_api::PayloadBytes(crate::shrine_screen::encode_view(&v)),
            )
            .is_ok()
        }),
        None => false,
    };
    if !sent && let Ok(mut v) = VIEWERS.lock() {
        v.remove(&me);
    }
}

fn show_open(host: &mut dyn ServerHost) {
    let open: Vec<u128> = VIEWERS.lock().map(|v| v.keys().copied().collect()).unwrap_or_default();
    for me in open {
        show(host, me);
    }
}

pub fn receive_act(player: u128, bytes: &[u8]) {
    if let Some(a) = crate::shrine_screen::decode_act(bytes)
        && let Ok(mut acts) = ACTS.lock()
        && acts.len() < 256
    {
        acts.push((player, a));
    }
}

fn act_tick(host: &mut dyn ServerHost) {
    let acts = ACTS.lock().map(|mut a| std::mem::take(&mut *a)).unwrap_or_default();
    for (me, act) in acts {
        let Some((dim, pos)) = VIEWERS.lock().ok().and_then(|v| v.get(&me).cloned()) else { continue };
        match act {
            Act::Closed => {
                if let Ok(mut v) = VIEWERS.lock() {
                    v.remove(&me);
                }
                continue;
            }
            Act::Toggle(kind, at) => {
                let Some(level) = host.level(&dim) else { continue };
                let near = in_reach(pos, at) && crate::block_at(host, level, at).is_some_and(|b| crate::faces::is_head(&b));
                let sources: Vec<Pos> = all(host).iter().filter(|n| n.dim == dim && is_source(host, n)).map(|n| n.pos).collect();
                with_nets(host, |nets| {
                    let done = match kind {
                        Kind::Shrine => toggle_join(nets, me, &dim, pos, at, &sources),
                        _ => toggle_head(nets, me, &dim, pos, at, near),
                    };
                    ((), done)
                });
            }
        }
        show(host, me);
    }
}

/// Joins or parts the shrine at `pos` and the one at `at`: one of them is a source, the other isn't.
fn toggle_join(nets: &mut [Net], me: u128, dim: &str, pos: Pos, at: Pos, sources: &[Pos]) -> bool {
    let (far, source) = match (sources.contains(&pos), sources.contains(&at)) {
        (true, false) => (at, pos),
        (false, true) => (pos, at),
        _ => return false,
    };
    if !nets.iter().any(|n| n.dim == dim && n.pos == source && n.owner == me) {
        return false;
    }
    let Some(net) = nets.iter_mut().find(|n| n.dim == dim && n.pos == far && n.owner == me) else { return false };
    net.source = if net.source == Some(source) { None } else { Some(source) };
    true
}

/// Links or unlinks the shrine at `pos` and the controller or connector at `at`.
fn toggle_head(nets: &mut [Net], me: u128, dim: &str, pos: Pos, at: Pos, near: bool) -> bool {
    let Some(net) = nets.iter_mut().find(|n| n.dim == dim && n.pos == pos && n.owner == me) else { return false };
    if let Some(i) = net.heads.iter().position(|h| *h == at) {
        net.heads.remove(i);
    } else if near && net.heads.len() < MAX_HEADS {
        net.heads.push(at);
    } else {
        return false;
    }
    true
}

pub fn item_lines() -> Vec<String> {
    vec![
        "§7One inside your Faith Altar sends power and storage".to_owned(),
        "§7to your other shrines, however far".to_owned(),
        format!("§7Links Universal Controllers and Connectors within {REACH} blocks"),
        format!("§8Each far shrine: 1 ☆E every {} minutes", UPKEEP_SECONDS / 60),
        format!("§8Near your Faith Altar ({REACH} blocks): your pool holds {} ☆E more", crate::shrine::SHRINE_ROOM),
        format!("§8Use a Max Doll Point on it: a Faith Energy Point for {POINT_COST} ☆E"),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    const OW: &str = "minecraft:overworld";

    fn net(x: i32) -> Net {
        Net { dim: OW.into(), pos: [x, 64, 0], owner: 7, source: None, heads: vec![] }
    }

    #[test]
    fn nets_are_kept_as_written_and_old_ones_are_read() {
        let nets = vec![net(1), Net { source: Some([1, 64, 0]), heads: vec![[-9, 60, 4], [2, 3, 4]], ..net(900) }];
        assert_eq!(decode(&encode(&nets)), nets);
        let old = decode("S\tminecraft:overworld\t1\t2\t-3\nL\t5\t0\t0\t0\t1\t0\text\t2\t10000\n");
        assert_eq!(old, [Net { pos: [1, 2, -3], owner: 0, ..net(0) }]);
    }

    #[test]
    fn a_far_shrine_joins_only_a_source_and_only_its_owners() {
        let mut nets = vec![net(1), net(900), net(1800), Net { owner: 8, ..net(50) }];
        let sources = [[1, 64, 0]];
        assert!(toggle_join(&mut nets, 7, OW, [900, 64, 0], [1, 64, 0], &sources));
        assert!(joins(&nets[1], &nets[0]) && !joins(&nets[0], &nets[1]));
        // From the source's own screen, too; again parts them.
        assert!(toggle_join(&mut nets, 7, OW, [1, 64, 0], [1800, 64, 0], &sources) && joins(&nets[2], &nets[0]));
        assert!(toggle_join(&mut nets, 7, OW, [1, 64, 0], [900, 64, 0], &sources) && !joins(&nets[1], &nets[0]));
        assert!(!toggle_join(&mut nets, 7, OW, [900, 64, 0], [1800, 64, 0], &sources));
        assert!(!toggle_join(&mut nets, 8, OW, [50, 64, 0], [1, 64, 0], &sources));
        assert!(!toggle_join(&mut nets, 7, OW, [1, 64, 0], [50, 64, 0], &sources));
    }

    #[test]
    fn heads_link_near_by_and_a_few_only() {
        let mut nets = vec![net(0)];
        assert!(in_reach([0, 0, 0], [REACH, -REACH, 3]) && !in_reach([0, 0, 0], [REACH + 1, 0, 0]));
        assert!(!toggle_head(&mut nets, 7, OW, [0, 64, 0], [1, 1, 1], false));
        assert!(!toggle_head(&mut nets, 8, OW, [0, 64, 0], [1, 1, 1], true));
        for i in 0..MAX_HEADS as i32 {
            assert!(toggle_head(&mut nets, 7, OW, [0, 64, 0], [i, 1, 1], true));
        }
        assert!(!toggle_head(&mut nets, 7, OW, [0, 64, 0], [99, 1, 1], true));
        assert!(toggle_head(&mut nets, 7, OW, [0, 64, 0], [3, 1, 1], false));
        assert_eq!(nets[0].heads.len(), MAX_HEADS - 1);
    }

    #[test]
    fn chunks_are_held_once_each_and_never_too_many() {
        assert_eq!(chunks([[0, 0, 0], [15, 0, 15], [-1, 0, 0]]), [[0, 0], [-1, 0]]);
        assert_eq!(chunks((0..200).map(|i| [i * 16, 0, 0])).len(), MAX_CHUNKS);
    }
}
