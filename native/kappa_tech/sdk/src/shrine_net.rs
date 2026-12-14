//! The Faith Shrine as a wireless energy controller, after XNet's controller and its energy
//! channel (McJty, MIT): the shrine moves FE between the energy blocks linked to it, with no
//! cables, up to [`RANGE`] blocks away in its own dimension.
//!
//! Linking: sneak + right-click the shrine with an empty hand, then sneak + right-click energy
//! blocks (the face you click is the side it is reached from) to link or unlink them; sneak +
//! right-click the shrine again to stop. Right-click the shrine for its menu: each linked block,
//! left-click to switch Insert / Extract, right-click for its rate, shift-left-click for its
//! priority, shift-right-click to unlink it.
//!
//! Each tick, as XNet's energy channel does: the extract blocks (highest priority first) give up
//! to their rate, and that goes into the insert blocks, highest priority first, each up to its
//! rate.

use std::collections::HashMap;
use std::sync::{LazyLock, Mutex};

use mod_api::{Direction, ItemStack, LevelRef, MenuReplace, ServerHost, SoundSource, Text};

use crate::pipes::{self, SIDES};

pub const SHRINE: &str = crate::shrine::SHRINE;
/// How far a linked block may be (XNet's tier 2 antenna).
pub const RANGE: i32 = 500;
/// The rates a link can take, FE a tick (XNet's normal and advanced connectors, and more).
pub const RATES: [u32; 5] = [1_000, 10_000, 100_000, 1_000_000, 10_000_000];
const DEFAULT_RATE: u32 = 10_000;
pub const MAX_PRIORITY: i32 = 9;
const LINK_SECONDS: u64 = 120;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Insert,
    Extract,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Link {
    pub pos: [i32; 3],
    /// The face clicked: the block is reached from that side.
    pub face: [i32; 3],
    pub mode: Mode,
    pub priority: i32,
    pub rate: u32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Net {
    pub dim: String,
    pub pos: [i32; 3],
    pub links: Vec<Link>,
}

// ---- Kept in <world>/kappa_tech/faith_shrines.tsv ----

pub fn encode(nets: &[Net]) -> String {
    let mut out = String::new();
    for n in nets {
        out += &format!("S\t{}\t{}\t{}\t{}\n", n.dim, n.pos[0], n.pos[1], n.pos[2]);
        for l in &n.links {
            let mode = if l.mode == Mode::Extract { "ext" } else { "ins" };
            out += &format!(
                "L\t{}\t{}\t{}\t{}\t{}\t{}\t{mode}\t{}\t{}\n",
                l.pos[0], l.pos[1], l.pos[2], l.face[0], l.face[1], l.face[2], l.priority, l.rate
            );
        }
    }
    out
}

pub fn decode(text: &str) -> Vec<Net> {
    let mut nets: Vec<Net> = Vec::new();
    for line in text.lines() {
        let f: Vec<&str> = line.split('\t').collect();
        let n = |i: usize| f.get(i).and_then(|v| v.parse::<i32>().ok());
        match f.first() {
            Some(&"S") if f.len() == 5 => {
                if let (Some(x), Some(y), Some(z)) = (n(2), n(3), n(4)) {
                    nets.push(Net { dim: f[1].to_owned(), pos: [x, y, z], links: Vec::new() });
                }
            }
            Some(&"L") if f.len() == 10 => {
                let (Some(net), Some(x), Some(y), Some(z), Some(a), Some(b), Some(c), Some(p)) =
                    (nets.last_mut(), n(1), n(2), n(3), n(4), n(5), n(6), n(8))
                else {
                    continue;
                };
                let rate = f[9].parse::<u32>().unwrap_or(DEFAULT_RATE);
                let mode = if f[7] == "ext" { Mode::Extract } else { Mode::Insert };
                net.links.push(Link { pos: [x, y, z], face: [a, b, c], mode, priority: p, rate });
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

fn with_net<R>(host: &dyn ServerHost, dim: &str, pos: [i32; 3], f: impl FnOnce(&mut Net) -> (R, bool)) -> Option<R> {
    with_nets(host, |all| {
        let i = match all.iter().position(|n| n.dim == dim && n.pos == pos) {
            Some(i) => i,
            None => {
                all.push(Net { dim: dim.to_owned(), pos, links: Vec::new() });
                all.len() - 1
            }
        };
        f(&mut all[i])
    })
}

/// Whether `link` is within reach of a shrine at `pos`.
pub fn in_range(pos: [i32; 3], link: [i32; 3]) -> bool {
    (0..3).all(|i| (pos[i] - link[i]).abs() <= RANGE)
}

/// The order XNet serves its connectors in: highest priority first, then as linked.
pub fn by_priority(links: &[Link], mode: Mode) -> Vec<Link> {
    let mut out: Vec<Link> = links.iter().filter(|l| l.mode == mode).cloned().collect();
    out.sort_by(|a, b| b.priority.cmp(&a.priority));
    out
}

fn side_of(face: [i32; 3]) -> Direction {
    SIDES.iter().find(|(d, _)| *d == face).map_or(Direction::Up, |(_, s)| *s)
}

// ---- Linking ----

/// Who is linking to which shrine, until when (a tick count).
static LINKING: LazyLock<Mutex<HashMap<u128, (String, [i32; 3], u64)>>> = LazyLock::new(Default::default);

fn bar(host: &mut dyn ServerHost, player: u128, line: String) {
    if let Some(p) = host.player(player) {
        let _ = p.action_bar(host, Text::literal(line));
    }
}

fn short(block: &str) -> &str {
    let id = block.split('[').next().unwrap_or(block);
    id.split(':').nth(1).unwrap_or(id)
}

/// A right-click on a block: the shrine's menu and linking. Some when it was handled.
pub fn click_block(host: &mut dyn ServerHost, click: &mod_api::BlockClick<'_>) -> Option<()> {
    let me = click.player;
    let player = host.player(me)?;
    let level = player.level(host)?;
    let dim = level.dimension_id().to_owned();
    let here = crate::block_at(host, level, click.pos)?;
    let here_id = here.split('[').next().unwrap_or(&here).to_owned();
    let sneaking = player.is_secondary_use_active(host) == Some(true);
    let now = crate::ticks();
    let linking = LINKING.lock().ok().and_then(|l| l.get(&me).cloned()).filter(|(_, _, until)| *until > now);
    if here_id == SHRINE {
        if sneaking && click.stack.is_some() {
            return None;
        }
        if !crate::fresh_click(me) {
            return Some(());
        }
        if sneaking {
            let same = linking.as_ref().is_some_and(|(d, p, _)| *d == dim && *p == click.pos);
            if let Ok(mut l) = LINKING.lock() {
                if same {
                    l.remove(&me);
                } else {
                    l.insert(me, (dim.clone(), click.pos, now + LINK_SECONDS * 20));
                }
            }
            let line = if same {
                "Linking ended".to_owned()
            } else {
                with_net(host, &dim, click.pos, |_| ((), true));
                "Linking: sneak + right-click energy blocks to link or unlink them".to_owned()
            };
            bar(host, me, line);
        } else {
            open(host, me, &dim, click.pos, 0);
        }
        return Some(());
    }
    let (ldim, shrine, _) = linking?;
    if !sneaking || click.stack.is_some() || ldim != dim {
        return None;
    }
    if !crate::fresh_click(me) {
        return Some(());
    }
    if !in_range(shrine, click.pos) {
        bar(host, me, format!("Too far from the shrine (more than {RANGE} blocks)"));
        return Some(());
    }
    let face = click.hit.face;
    if pipes::energy_end_at(host, level, click.pos, side_of(face), &here).is_none() {
        bar(host, me, format!("{} holds no energy", short(&here)));
        return Some(());
    }
    let generator = pipes::is_generator(&here);
    let line = with_net(host, &dim, shrine, |n| {
        if let Some(i) = n.links.iter().position(|l| l.pos == click.pos) {
            n.links.remove(i);
            (format!("Unlinked {} ({} linked)", short(&here), n.links.len()), true)
        } else {
            let mode = if generator { Mode::Extract } else { Mode::Insert };
            n.links.push(Link { pos: click.pos, face, mode, priority: 0, rate: DEFAULT_RATE });
            let m = if generator { "extract" } else { "insert" };
            (format!("Linked {} to {m} ({} linked)", short(&here), n.links.len()), true)
        }
    })?;
    if let Ok(mut l) = LINKING.lock()
        && let Some(e) = l.get_mut(&me)
    {
        e.2 = now + LINK_SECONDS * 20;
    }
    let at = click.pos.map(|v| f64::from(v) + 0.5);
    level.play_sound(host, "minecraft:block.amethyst_block.chime", at, SoundSource::Blocks, 1.0, 1.2);
    bar(host, me, line);
    Some(())
}

// ---- The tick: XNet's energy channel ----

/// FE each shrine moved in the last second, for its menu.
static MOVED: LazyLock<Mutex<HashMap<(String, [i32; 3]), (u64, u64)>>> = LazyLock::new(Default::default);

pub fn tick(host: &mut dyn ServerHost) {
    let now = crate::ticks();
    let nets = with_nets(host, |n| (n.clone(), false)).unwrap_or_default();
    let mut gone = Vec::new();
    for net in nets {
        let Some(level) = host.level(&net.dim) else { continue };
        if !crate::is_loaded_at(host, level, net.pos) {
            continue;
        }
        if now % 20 == 0 && crate::block_at(host, level, net.pos).is_none_or(|b| !b.starts_with(SHRINE)) {
            gone.push((net.dim.clone(), net.pos));
            continue;
        }
        let moved = run(host, level, &net);
        if let Ok(mut m) = MOVED.lock() {
            let e = m.entry((net.dim.clone(), net.pos)).or_insert((0, 0));
            e.0 += moved;
            if now % 20 == 0 {
                *e = (0, e.0);
            }
        }
    }
    if !gone.is_empty() {
        with_nets(host, |all| {
            all.retain(|n| !gone.contains(&(n.dim.clone(), n.pos)));
            ((), true)
        });
    }
}

/// One tick of a shrine: how much FE it moved.
fn run(host: &mut dyn ServerHost, level: LevelRef, net: &Net) -> u64 {
    let extract = by_priority(&net.links, Mode::Extract);
    let insert = by_priority(&net.links, Mode::Insert);
    if extract.is_empty() || insert.is_empty() {
        return 0;
    }
    let mut room: Vec<u32> = insert.iter().map(|l| l.rate).collect();
    let mut total = 0u64;
    for from in &extract {
        if !crate::is_loaded_at(host, level, from.pos) {
            continue;
        }
        let mut left = from.rate;
        for (i, to) in insert.iter().enumerate() {
            if left == 0 {
                break;
            }
            if room[i] == 0 || to.pos == from.pos || !crate::is_loaded_at(host, level, to.pos) {
                continue;
            }
            let went = pipes::move_at(host, level, &net.dim, (from.pos, side_of(from.face)), (to.pos, side_of(to.face)), left.min(room[i]));
            left -= went.min(left);
            room[i] -= went.min(room[i]);
            total += u64::from(went);
        }
    }
    total
}

// ---- The menu ----

const PER_PAGE: usize = 45;
const INFO: usize = 45;
const BACK: usize = 48;
const NEXT: usize = 50;
const LINK: usize = 53;

/// Who has which shrine's menu open: its window, the shrine and the page.
static VIEWERS: LazyLock<Mutex<HashMap<u128, (i32, String, [i32; 3], usize)>>> = LazyLock::new(Default::default);

fn shown(host: &dyn ServerHost, id: &str, name: &str, lore: &[String]) -> Option<ItemStack> {
    let mut stack = crate::stack_of(host, id).or_else(|| crate::stack_of(host, "minecraft:paper"))?;
    let lore: Vec<Text> = lore.iter().map(|l| Text::literal(l.clone())).collect();
    let _ = stack.set_display(host, Some(&Text::literal(name.to_owned())), &lore);
    Some(stack)
}

fn rate_text(rate: u32) -> String {
    crate::shrine::grouped(u64::from(rate))
}

fn items(host: &dyn ServerHost, dim: &str, pos: [i32; 3], page: usize) -> Vec<Option<ItemStack>> {
    let net = with_nets(host, |all| (all.iter().find(|n| n.dim == dim && n.pos == pos).cloned(), false)).flatten();
    let links = net.map(|n| n.links).unwrap_or_default();
    let level = host.level(dim);
    let mut out: Vec<Option<ItemStack>> = vec![None; 54];
    for (slot, l) in links.iter().skip(page * PER_PAGE).take(PER_PAGE).enumerate() {
        let block = level.and_then(|lv| crate::block_at(host, lv, l.pos)).unwrap_or_default();
        let id = block.split('[').next().unwrap_or_default().to_owned();
        let mode = match l.mode {
            Mode::Insert => "§aInsert",
            Mode::Extract => "§cExtract",
        };
        out[slot] = shown(host, &id, &format!("§f{} §7{}, {}, {}", short(&block), l.pos[0], l.pos[1], l.pos[2]), &[
            mode.to_owned(),
            format!("§7Rate: §f{} FE/t", rate_text(l.rate)),
            format!("§7Priority: §f{}", l.priority),
            "§8Left: insert/extract  Right: rate".to_owned(),
            "§8Shift-left: priority  Shift-right: unlink".to_owned(),
        ]);
    }
    let moved = MOVED.lock().ok().and_then(|m| m.get(&(dim.to_owned(), pos)).map(|e| e.1)).unwrap_or(0);
    let ins = links.iter().filter(|l| l.mode == Mode::Insert).count();
    out[INFO] = shown(host, "minecraft:nether_star", "§bFaith Shrine", &[
        format!("§7Linked: §f{} §7({} insert, {} extract)", links.len(), ins, links.len() - ins),
        format!("§7Moved: §f{} FE/s", crate::shrine::grouped(moved)),
        format!("§7Reach: §f{RANGE} blocks"),
    ]);
    if page > 0 {
        out[BACK] = shown(host, "minecraft:arrow", "§fBack", &[]);
    }
    if links.len() > (page + 1) * PER_PAGE {
        out[NEXT] = shown(host, "minecraft:arrow", "§fNext", &[]);
    }
    out[LINK] = shown(host, "minecraft:chain", "§fLink blocks", &[
        "§7Sneak + right-click the shrine,".to_owned(),
        "§7then sneak + right-click energy blocks".to_owned(),
    ]);
    out
}

fn open(host: &mut dyn ServerHost, player: u128, dim: &str, pos: [i32; 3], page: usize) {
    let list = items(host, dim, pos, page);
    if let Ok(Some(window)) = host.open_menu(player, 6, Text::literal("Faith Shrine"), list, MenuReplace::CloseFirst)
        && let Ok(mut v) = VIEWERS.lock()
    {
        v.insert(player, (window, dim.to_owned(), pos, page));
    }
}

pub fn menu_clicked(host: &mut dyn ServerHost, event: &mod_api::MenuClickedEvent) {
    let Some((window, dim, pos, page)) = VIEWERS.lock().ok().and_then(|v| v.get(&event.uuid).cloned()) else { return };
    if window != event.window || event.slot < 0 {
        return;
    }
    let slot = event.slot as usize;
    let shift = event.mode == 1;
    let right = event.button == 1;
    let mut page = page;
    match slot {
        BACK => page = page.saturating_sub(1),
        NEXT => page += 1,
        LINK => {
            let now = crate::ticks();
            if let Ok(mut l) = LINKING.lock() {
                l.insert(event.uuid, (dim.clone(), pos, now + LINK_SECONDS * 20));
            }
            bar(host, event.uuid, "Linking: sneak + right-click energy blocks to link or unlink them".to_owned());
        }
        n if n < PER_PAGE => {
            let i = page * PER_PAGE + n;
            with_net(host, &dim, pos, |net| {
                let Some(l) = net.links.get_mut(i) else { return ((), false) };
                match (shift, right) {
                    (false, false) => l.mode = if l.mode == Mode::Insert { Mode::Extract } else { Mode::Insert },
                    (false, true) => {
                        let at = RATES.iter().position(|r| *r == l.rate).map_or(0, |p| (p + 1) % RATES.len());
                        l.rate = RATES[at];
                    }
                    (true, false) => l.priority = if l.priority >= MAX_PRIORITY { -MAX_PRIORITY } else { l.priority + 1 },
                    (true, true) => {
                        net.links.remove(i);
                    }
                }
                ((), true)
            });
        }
        _ => return,
    }
    if let Ok(mut v) = VIEWERS.lock()
        && let Some(e) = v.get_mut(&event.uuid)
    {
        e.3 = page;
    }
    let list = items(host, &dim, pos, page);
    let _ = host.menu_set_items(event.uuid, window, list);
}

pub fn menu_closed(event: &mod_api::MenuClosedEvent) {
    if let Ok(mut v) = VIEWERS.lock()
        && v.get(&event.uuid).is_some_and(|e| e.0 == event.window)
    {
        v.remove(&event.uuid);
    }
}

/// Each second: open menus show the shrine as it is now.
pub fn refresh(host: &mut dyn ServerHost) {
    let open: Vec<(u128, (i32, String, [i32; 3], usize))> =
        VIEWERS.lock().map(|v| v.iter().map(|(k, e)| (*k, e.clone())).collect()).unwrap_or_default();
    for (player, (window, dim, pos, page)) in open {
        let list = items(host, &dim, pos, page);
        let _ = host.menu_set_items(player, window, list);
    }
}

pub fn item_lines() -> Vec<String> {
    vec![
        "§7A wireless energy controller, after XNet's".to_owned(),
        "§7Sneak + right-click it, then sneak + right-click".to_owned(),
        "§7energy blocks to link them; right-click for its menu".to_owned(),
        format!("§8Reach {RANGE} blocks, up to {} FE/t a link", rate_text(RATES[RATES.len() - 1])),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn link(pos: i32, mode: Mode, priority: i32) -> Link {
        Link { pos: [pos, 0, 0], face: [0, 1, 0], mode, priority, rate: DEFAULT_RATE }
    }

    #[test]
    fn nets_are_kept_as_written() {
        let nets = vec![
            Net { dim: "minecraft:overworld".into(), pos: [1, 64, -3], links: vec![link(5, Mode::Extract, 2), link(-7, Mode::Insert, -1)] },
            Net { dim: "minecraft:the_nether".into(), pos: [0, 0, 0], links: vec![] },
        ];
        assert_eq!(decode(&encode(&nets)), nets);
    }

    #[test]
    fn highest_priority_goes_first() {
        let links = vec![link(1, Mode::Insert, 0), link(2, Mode::Insert, 5), link(3, Mode::Extract, 1), link(4, Mode::Insert, 5)];
        let order: Vec<i32> = by_priority(&links, Mode::Insert).iter().map(|l| l.pos[0]).collect();
        assert_eq!(order, vec![2, 4, 1]);
        assert_eq!(by_priority(&links, Mode::Extract).len(), 1);
    }

    #[test]
    fn reach_is_a_box() {
        assert!(in_range([0, 0, 0], [RANGE, -RANGE, 3]));
        assert!(!in_range([0, 0, 0], [RANGE + 1, 0, 0]));
    }
}
