//! The energies besides FE, kept with each player: Experience Energy, Point Energy and Faith
//! Energy (☆E). Nothing makes or spends the first two yet; faith is gathered by the player's Faith
//! Shrines (`shrine.rs`), one pool for all of them.
//!
//! - **Experience Energy** is FE made into experience, but flat: every level costs the same
//!   50,000 FE, with none of vanilla's climb. It shows after the experience level over the hotbar,
//!   a blue `+22` after the green `30`. It does nothing yet.
//! - **Point Energy** is only kept, and does nothing yet.
//!
//! Both are kept in `<world>/kappa_tech/energies.tsv`, and each player's client is told its
//! Experience Energy levels when they change.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{LazyLock, Mutex};

use mod_api::{ClientHost, ServerHost};

/// The FE one level of Experience Energy holds.
pub const EXP_FE_PER_LEVEL: u64 = 50_000;

/// The payload telling a client its Experience Energy levels.
pub const PAYLOAD: &str = "kappa_tech:energies";

/// A player's two energies.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Energies {
    /// Experience Energy, as the FE it holds.
    pub exp_fe: u64,
    /// Point Energy.
    pub points: u64,
    /// Faith Energy (☆E): the pool every shrine the player owns shares.
    pub faith: u64,
}

impl Energies {
    /// The whole levels of Experience Energy.
    pub fn exp_levels(&self) -> u64 {
        self.exp_fe / EXP_FE_PER_LEVEL
    }
}

#[derive(Debug, Default, PartialEq)]
pub struct Book {
    pub players: HashMap<u128, Energies>,
}

impl Book {
    /// `uuid exp_fe points faith` a line, tab-separated, the uuid in hex. Older files have no
    /// faith column.
    pub fn encode(&self) -> String {
        let mut rows: Vec<_> = self.players.iter().filter(|(_, e)| **e != Energies::default()).collect();
        rows.sort_by_key(|(u, _)| **u);
        rows.iter().map(|(u, e)| format!("{u:032x}\t{}\t{}\t{}\n", e.exp_fe, e.points, e.faith)).collect()
    }

    pub fn decode(text: &str) -> Self {
        let mut out = Self::default();
        for line in text.lines() {
            let f: Vec<&str> = line.split('\t').collect();
            let (u, exp, points, faith) = match f.as_slice() {
                [u, exp, points] => (u, exp, points, "0"),
                [u, exp, points, faith] => (u, exp, points, *faith),
                _ => continue,
            };
            if let (Ok(u), Ok(exp_fe), Ok(points), Ok(faith)) =
                (u128::from_str_radix(u, 16), exp.parse(), points.parse(), faith.parse())
            {
                out.players.insert(u, Energies { exp_fe, points, faith });
            }
        }
        out
    }
}

/// The open world's book, and whether it changed since it was written.
static BOOK: LazyLock<Mutex<Option<(PathBuf, Book, bool)>>> = LazyLock::new(Default::default);
/// Seconds since the book was last written.
static SINCE_SAVED: Mutex<u32> = Mutex::new(0);
/// How often a changed book is written: faith moves every 5 ticks, the disk need not.
const SAVE_EVERY_SECONDS: u32 = 5;
/// What each player's client was told last.
static SENT: LazyLock<Mutex<HashMap<u128, u64>>> = LazyLock::new(Default::default);
/// The client's: its Experience Energy levels.
static CLIENT_LEVELS: Mutex<u64> = Mutex::new(0);

fn with_book<R>(host: &dyn ServerHost, f: impl FnOnce(&mut Book) -> (R, bool)) -> Option<R> {
    let path = host.world_dir()?.join(crate::machines::NS).join("energies.tsv");
    let mut guard = BOOK.lock().ok()?;
    if guard.as_ref().is_none_or(|(p, _, _)| *p != path) {
        // Another world: the last one's changes are written before it is let go.
        if let Some((old, book, true)) = guard.as_ref() {
            crate::write(old, &book.encode());
        }
        let text = std::fs::read_to_string(&path).unwrap_or_default();
        *guard = Some((path.clone(), Book::decode(&text), false));
    }
    let (_, book, dirty) = guard.as_mut()?;
    let (result, changed) = f(book);
    *dirty |= changed;
    Some(result)
}

/// Writes the book if it changed: every few seconds, and when the server stops.
pub fn save(force: bool) {
    let Ok(mut since) = SINCE_SAVED.lock() else { return };
    *since += 1;
    if !force && *since < SAVE_EVERY_SECONDS {
        return;
    }
    *since = 0;
    if let Ok(mut guard) = BOOK.lock()
        && let Some((path, book, dirty)) = guard.as_mut()
        && *dirty
    {
        crate::write(path, &book.encode());
        *dirty = false;
    }
}

/// A player's energies.
#[allow(dead_code)]
pub fn of(host: &dyn ServerHost, player: u128) -> Energies {
    with_book(host, |b| (b.players.get(&player).copied().unwrap_or_default(), false)).unwrap_or_default()
}

/// Adds (or, negative, takes) Experience Energy FE and Point Energy: what the player has after.
/// Nothing calls it yet.
#[allow(dead_code)]
pub fn add(host: &dyn ServerHost, player: u128, exp_fe: i64, points: i64) -> Energies {
    with_book(host, |b| {
        let e = b.players.entry(player).or_default();
        e.exp_fe = e.exp_fe.saturating_add_signed(exp_fe);
        e.points = e.points.saturating_add_signed(points);
        (*e, true)
    })
    .unwrap_or_default()
}

/// Adds `gain` ☆E to `player`'s pool: what it holds after.
pub fn add_faith(host: &dyn ServerHost, player: u128, gain: u64) -> u64 {
    with_book(host, |b| {
        let e = b.players.entry(player).or_default();
        e.faith = e.faith.saturating_add(gain);
        (e.faith, true)
    })
    .unwrap_or(0)
}

/// Moves up to `amount` ☆E from `from`'s pool to `to`'s: what moved.
pub fn move_faith(host: &dyn ServerHost, from: u128, to: u128, amount: u64) -> u64 {
    if from == to {
        return 0;
    }
    with_book(host, |b| {
        let have = b.players.get(&from).map_or(0, |e| e.faith);
        let moved = amount.min(have);
        if moved == 0 {
            return (0, false);
        }
        b.players.entry(from).or_default().faith -= moved;
        let e = b.players.entry(to).or_default();
        e.faith = e.faith.saturating_add(moved);
        (moved, true)
    })
    .unwrap_or(0)
}

/// Each second: each player's client told its Experience Energy levels, when they changed.
pub fn tick(host: &mut dyn ServerHost) {
    save(false);
    let players = host.players().server_players();
    for player in players {
        let uuid = player.uuid();
        let levels = of(host, uuid).exp_levels();
        let fresh = SENT.lock().is_ok_and(|mut s| s.insert(uuid, levels) != Some(levels));
        // Nothing to say to a player who has none and was never told any.
        if fresh && (levels > 0 || SENT.lock().is_ok_and(|s| s.contains_key(&uuid))) {
            let _ = player.send_payload(host, &mod_api::PayloadId(PAYLOAD.into()), mod_api::PayloadBytes(levels.to_le_bytes().to_vec()));
        }
    }
}

/// The client's side of [`PAYLOAD`].
pub fn receive(bytes: &[u8]) {
    if let Ok(b) = <[u8; 8]>::try_from(bytes)
        && let Ok(mut c) = CLIENT_LEVELS.lock()
    {
        *c = u64::from_le_bytes(b);
    }
}

/// The blue `+22` after the experience level over the hotbar, where vanilla draws it.
pub fn draw_hud(host: &dyn ClientHost, draw: &mut dyn mod_api::DrawContext) {
    let levels = CLIENT_LEVELS.lock().map(|c| *c).unwrap_or(0);
    if levels == 0 {
        return;
    }
    let Some(player) = host.local_player() else { return };
    let level = player.experience(host).map_or(0, |e| e.level);
    let [w, h] = draw.size();
    // Vanilla's level: green, centred, 31 above the bottom (and 4 more for the font's top).
    let shown = if level > 0 { draw.text_width(&level.to_string()) } else { 0.0 };
    let plus = format!("+{levels}");
    let x = if level > 0 { (w + shown) / 2.0 + 3.0 } else { (w - draw.text_width(&plus)) / 2.0 };
    let y = h - 31.0 - 4.0;
    // Outlined as vanilla's level is: dark first, then the colour.
    for (dx, dy) in [(1.0, 0.0), (-1.0, 0.0), (0.0, 1.0), (0.0, -1.0)] {
        draw.text(&plus, [x + dx, y + dy], 0xFF00_0000, false);
    }
    draw.text(&plus, [x, y], 0xFF55_A8FF, false);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_level_is_a_flat_50k_fe() {
        let e = |fe| Energies { exp_fe: fe, points: 0, faith: 0 };
        assert_eq!(e(0).exp_levels(), 0);
        assert_eq!(e(49_999).exp_levels(), 0);
        assert_eq!(e(50_000).exp_levels(), 1);
        assert_eq!(e(1_100_000).exp_levels(), 22);
    }

    #[test]
    fn the_book_is_kept() {
        let mut b = Book::default();
        b.players.insert(0xABC, Energies { exp_fe: 150_000, points: 7, faith: 3 });
        b.players.insert(0xDEF, Energies::default());
        let text = b.encode();
        assert_eq!(text.lines().count(), 1);
        b.players.remove(&0xDEF);
        assert_eq!(Book::decode(&text), b);
        assert!(Book::decode("junk\nzz\t1\t2\n").players.is_empty());
        // A file from before faith reads with none.
        let old = Book::decode("00000000000000000000000000000abc\t5\t6\n");
        assert_eq!(old.players[&0xABC], Energies { exp_fe: 5, points: 6, faith: 0 });
    }
}
