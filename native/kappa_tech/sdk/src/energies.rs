//! The energies besides FE, kept with each player: Point Energy and Faith Energy (☆E), which the
//! player's Faith Shrines gather (`shrine.rs`), one pool for all of them. Virtual Experience is
//! kept apart, where other mods can spend it (`vexp.rs`); here it is told to clients and drawn.
//!
//! - **Virtual Experience** is flat: every level costs the same, with none of vanilla's climb. It
//!   shows after the experience level over the hotbar, a blue `+22` after the green `30`.
//! - **Point Energy** is only kept, up to what the player's heart holds, and does nothing yet.
//! - A kappa's heart holds FE too (`hearts.rs`), kept here with the rest.
//!
//! They are kept in `<world>/kappa_tech/energies.tsv`, and each player's client is told its
//! Virtual Experience levels when they change.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{LazyLock, Mutex};

use mod_api::{ClientHost, ServerHost};

/// The payload telling a client its Virtual Experience levels.
pub const PAYLOAD: &str = "kappa_tech:energies";

/// A player's energies.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Energies {
    /// Point Energy.
    pub points: u64,
    /// Faith Energy (☆E): the pool every shrine the player owns shares.
    pub faith: u64,
    /// The FE in a kappa's heart.
    pub heart_fe: u64,
}

#[derive(Debug, Default, PartialEq)]
pub struct Book {
    pub players: HashMap<u128, Energies>,
}

impl Book {
    /// `uuid 0 points faith heart_fe` a line, tab-separated, the uuid in hex. The second column was
    /// for Virtual Experience before any could be made, and is always 0. Older files have no
    /// heart column, or no faith either.
    pub fn encode(&self) -> String {
        let mut rows: Vec<_> = self.players.iter().filter(|(_, e)| **e != Energies::default()).collect();
        rows.sort_by_key(|(u, _)| **u);
        rows.iter().map(|(u, e)| format!("{u:032x}\t0\t{}\t{}\t{}\n", e.points, e.faith, e.heart_fe)).collect()
    }

    pub fn decode(text: &str) -> Self {
        let mut out = Self::default();
        for line in text.lines() {
            let f: Vec<&str> = line.split('\t').collect();
            let (u, points, faith, heart) = match f.as_slice() {
                [u, _, points] => (u, points, "0", "0"),
                [u, _, points, faith] => (u, points, *faith, "0"),
                [u, _, points, faith, heart] => (u, points, *faith, *heart),
                _ => continue,
            };
            if let (Ok(u), Ok(points), Ok(faith), Ok(heart_fe)) =
                (u128::from_str_radix(u, 16), points.parse(), faith.parse(), heart.parse())
            {
                out.players.insert(u, Energies { points, faith, heart_fe });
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
/// The client's: its Virtual Experience levels.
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
pub fn of(host: &dyn ServerHost, player: u128) -> Energies {
    with_book(host, |b| (b.players.get(&player).copied().unwrap_or_default(), false)).unwrap_or_default()
}

/// `player`'s energies, with no more Point Energy than their heart holds: a heart that has become
/// a kappa's has room for one less.
pub fn keep_points_under(host: &dyn ServerHost, player: u128, cap: u64) -> Energies {
    with_book(host, |b| match b.players.get_mut(&player) {
        Some(e) if e.points > cap => {
            e.points = cap;
            (*e, true)
        }
        e => (e.map(|e| *e).unwrap_or_default(), false),
    })
    .unwrap_or_default()
}

/// Puts `gain` FE in `player`'s heart, up to `cap`: what it holds after.
pub fn add_heart_fe(host: &dyn ServerHost, player: u128, gain: u64, cap: u64) -> u64 {
    with_book(host, |b| {
        let e = b.players.entry(player).or_default();
        e.heart_fe = e.heart_fe.saturating_add(gain).min(cap.max(e.heart_fe));
        (e.heart_fe, gain > 0)
    })
    .unwrap_or(0)
}

/// Takes `cost` FE from `player`'s heart, when it has it all.
pub fn take_heart_fe(host: &dyn ServerHost, player: u128, cost: u64) -> bool {
    with_book(host, |b| match b.players.get_mut(&player) {
        Some(e) if e.heart_fe >= cost => {
            e.heart_fe -= cost;
            (true, cost > 0)
        }
        _ => (false, false),
    })
    .unwrap_or(false)
}

/// Adds `gain` ☆E to `player`'s pool, up to `cap`: what it holds after. One already over keeps it.
pub fn add_faith(host: &dyn ServerHost, player: u128, gain: u64, cap: u64) -> u64 {
    with_book(host, |b| {
        let e = b.players.entry(player).or_default();
        e.faith = e.faith.saturating_add(gain).min(cap.max(e.faith));
        (e.faith, true)
    })
    .unwrap_or(0)
}

/// Takes `cost` ☆E from `player`'s pool, when it has it all.
pub fn take_faith(host: &dyn ServerHost, player: u128, cost: u64) -> bool {
    with_book(host, |b| match b.players.get_mut(&player) {
        Some(e) if e.faith >= cost => {
            e.faith -= cost;
            (true, cost > 0)
        }
        _ => (false, false),
    })
    .unwrap_or(false)
}

/// How many whole `each`s of `faith` are over `cap`, at most `most`.
fn over(faith: u64, cap: u64, each: u64, most: u64) -> u64 {
    (faith.saturating_sub(cap) / each).min(most)
}

/// Takes what `player`'s pool holds over `cap`, in whole `each`s, at most `most` of them: how many.
pub fn take_over(host: &dyn ServerHost, player: u128, cap: u64, each: u64, most: u64) -> u64 {
    with_book(host, |b| {
        let Some(e) = b.players.get_mut(&player) else { return (0, false) };
        let n = over(e.faith, cap, each, most);
        e.faith -= n * each;
        (n, n > 0)
    })
    .unwrap_or(0)
}

/// Moves up to `amount` ☆E from `from`'s pool to `to`'s, which holds up to `cap`: what moved.
pub fn move_faith(host: &dyn ServerHost, from: u128, to: u128, amount: u64, cap: u64) -> u64 {
    if from == to {
        return 0;
    }
    with_book(host, |b| {
        let have = b.players.get(&from).map_or(0, |e| e.faith);
        let room = cap.saturating_sub(b.players.get(&to).map_or(0, |e| e.faith));
        let moved = amount.min(have).min(room);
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

/// Each second: each player's client told its Virtual Experience levels, when they changed.
pub fn tick(host: &mut dyn ServerHost) {
    save(false);
    let players = host.players().server_players();
    for player in players {
        let uuid = player.uuid();
        let levels = u64::from(crate::vexp::of(host, uuid) / crate::vexp::LEVEL);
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
    fn only_whole_thousands_over_the_cap_are_taken() {
        assert_eq!(over(99_999, 100_000, 1_000, 576), 0);
        assert_eq!(over(100_999, 100_000, 1_000, 576), 0);
        assert_eq!(over(103_500, 100_000, 1_000, 576), 3);
        assert_eq!(over(103_500, 100_600, 1_000, 576), 2);
        assert_eq!(over(5_000_000, 100_000, 1_000, 576), 576);
    }

    #[test]
    fn the_book_is_kept() {
        let mut b = Book::default();
        b.players.insert(0xABC, Energies { points: 7, faith: 3, heart_fe: 4_999_955 });
        b.players.insert(0xDEF, Energies::default());
        let text = b.encode();
        assert_eq!(text.lines().count(), 1);
        b.players.remove(&0xDEF);
        assert_eq!(Book::decode(&text), b);
        assert!(Book::decode("junk\nzz\t1\t2\n").players.is_empty());
        // A file from before hearts reads with none, and one from before faith.
        let old = Book::decode("00000000000000000000000000000abc\t5\t6\t9\n");
        assert_eq!(old.players[&0xABC], Energies { points: 6, faith: 9, heart_fe: 0 });
        let old = Book::decode("00000000000000000000000000000abc\t5\t6\n");
        assert_eq!(old.players[&0xABC], Energies { points: 6, faith: 0, heart_fe: 0 });
    }
}
