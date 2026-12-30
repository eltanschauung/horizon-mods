//! The Faith Shrine's screen, in the Faith Altar's style (`altar_screen`): whether this shrine is
//! the source, its owner's faith, and a tile for each shrine to join and each Universal Controller
//! and Connector near enough to link. A click on a tile joins or parts it.
//!
//! The server sends what it shows when it changes and each second ([`VIEW_PAYLOAD`]); clicks go
//! back as acts ([`ACT_PAYLOAD`]).

use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};

use mod_api::{ClientHost, DrawContext};

use crate::altar_screen::{EDGE, GOLD, GREEN, GREY, PANEL, PURPLE, RED, TILE, TILE_HOVER, WHITE, centred, fit, frame, inside, item};
use crate::shrine::{UNIT, grouped};
use crate::shrine_net::{REACH, UPKEEP_SECONDS};

pub const VIEW_PAYLOAD: &str = "kappa_tech:shrine_view";
pub const ACT_PAYLOAD: &str = "kappa_tech:shrine_act";
const MOD_ID: &str = "kappa_tech";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Shrine,
    Controller,
    Connector,
}

impl Kind {
    const ALL: [Kind; 3] = [Kind::Shrine, Kind::Controller, Kind::Connector];

    fn code(self) -> u8 {
        Self::ALL.iter().position(|k| *k == self).unwrap_or(0) as u8
    }

    fn name(self) -> &'static str {
        match self {
            Self::Shrine => "Shrine",
            Self::Controller => "Controller",
            Self::Connector => "Connector",
        }
    }

    fn icon(self) -> &'static str {
        match self {
            Self::Shrine => crate::shrine::SHRINE,
            Self::Controller => crate::faces::CONTROLLER,
            Self::Connector => crate::faces::CONNECTOR,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Tile {
    pub kind: Kind,
    pub pos: [i32; 3],
    /// Joined or linked.
    pub on: bool,
    /// Working now.
    pub up: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct View {
    pub pos: [i32; 3],
    /// Whether it stands in its owner's Faith Altar.
    pub source: bool,
    pub faith: u64,
    /// How much the pool holds.
    pub cap: u64,
    /// How many joined shrines the owner pays for from here.
    pub upkeep: u32,
    pub tiles: Vec<Tile>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Act {
    Toggle(Kind, [i32; 3]),
    Closed,
}

const MAX_TILES: usize = 200;

fn put_pos(out: &mut Vec<u8>, pos: [i32; 3]) {
    pos.iter().for_each(|v| out.extend_from_slice(&v.to_le_bytes()));
}

fn read_pos(b: &[u8]) -> Option<[i32; 3]> {
    let n = |i: usize| Some(i32::from_le_bytes(b.get(i * 4..i * 4 + 4)?.try_into().ok()?));
    Some([n(0)?, n(1)?, n(2)?])
}

pub fn encode_view(v: &View) -> Vec<u8> {
    let mut out = Vec::new();
    put_pos(&mut out, v.pos);
    out.push(u8::from(v.source));
    out.extend_from_slice(&v.faith.to_le_bytes());
    out.extend_from_slice(&v.cap.to_le_bytes());
    out.extend_from_slice(&v.upkeep.to_le_bytes());
    for t in v.tiles.iter().take(MAX_TILES) {
        out.push(t.kind.code() | u8::from(t.on) << 4 | u8::from(t.up) << 5);
        put_pos(&mut out, t.pos);
    }
    out
}

pub fn decode_view(b: &[u8]) -> Option<View> {
    let tiles = b.get(33..)?;
    if tiles.len() % 13 != 0 {
        return None;
    }
    Some(View {
        pos: read_pos(b)?,
        source: b[12] != 0,
        faith: u64::from_le_bytes(b[13..21].try_into().ok()?),
        cap: u64::from_le_bytes(b[21..29].try_into().ok()?),
        upkeep: u32::from_le_bytes(b[29..33].try_into().ok()?),
        tiles: tiles
            .chunks_exact(13)
            .take(MAX_TILES)
            .map(|t| Some(Tile { kind: *Kind::ALL.get(usize::from(t[0] & 15))?, pos: read_pos(&t[1..])?, on: t[0] & 16 != 0, up: t[0] & 32 != 0 }))
            .collect::<Option<_>>()?,
    })
}

pub fn encode_act(a: Act) -> Vec<u8> {
    match a {
        Act::Closed => vec![0],
        Act::Toggle(kind, pos) => {
            let mut out = vec![1 + kind.code()];
            put_pos(&mut out, pos);
            out
        }
    }
}

pub fn decode_act(b: &[u8]) -> Option<Act> {
    match (b.first()?, b.len()) {
        (0, 1) => Some(Act::Closed),
        (k, 13) => Some(Act::Toggle(*Kind::ALL.get(usize::from(*k).checked_sub(1)?)?, read_pos(&b[1..])?)),
        _ => None,
    }
}

// ---- The client ----

static VIEW: Mutex<Option<View>> = Mutex::new(None);
static WANT_OPEN: AtomicBool = AtomicBool::new(false);
static OPEN: AtomicBool = AtomicBool::new(false);
static AGE: AtomicU32 = AtomicU32::new(0);
static FIRST_ROW: Mutex<usize> = Mutex::new(0);
static OUTBOX: Mutex<Vec<Act>> = Mutex::new(Vec::new());

pub fn is_open() -> bool {
    OPEN.load(Ordering::Relaxed)
}

/// Another of the mod's screens takes its place.
pub fn forget() {
    OPEN.store(false, Ordering::Relaxed);
    WANT_OPEN.store(false, Ordering::Relaxed);
}

pub fn ours(host: &dyn ClientHost, screen: &mod_api::ScreenView<'_>) -> bool {
    is_open() && screen.id == "mod" && host.mod_screen() == Some(MOD_ID)
}

pub fn receive_view(bytes: &[u8]) {
    let Some(v) = decode_view(bytes) else { return };
    if let Ok(mut view) = VIEW.lock() {
        *view = Some(v);
    }
    if !is_open() {
        WANT_OPEN.store(true, Ordering::Relaxed);
    }
}

fn act(a: Act) {
    if let Ok(mut out) = OUTBOX.lock()
        && out.len() < 64
    {
        out.push(a);
    }
}

pub fn client_tick(host: &mut dyn ClientHost) {
    if is_open() {
        let age = AGE.fetch_add(1, Ordering::Relaxed);
        if age > 2 && host.mod_screen() != Some(MOD_ID) {
            OPEN.store(false, Ordering::Relaxed);
            act(Act::Closed);
        }
    }
    if WANT_OPEN.swap(false, Ordering::Relaxed) {
        crate::altar_screen::forget();
        crate::face_screen::forget();
        if host.mod_screen() != Some(MOD_ID) {
            host.mod_screen_open(MOD_ID);
        }
        OPEN.store(true, Ordering::Relaxed);
        AGE.store(0, Ordering::Relaxed);
        if let Ok(mut f) = FIRST_ROW.lock() {
            *f = 0;
        }
    }
    let acts: Vec<Act> = OUTBOX.lock().map(|mut o| std::mem::take(&mut *o)).unwrap_or_default();
    for a in acts {
        let _ = host.send_payload_to_server(&mod_api::PayloadId(ACT_PAYLOAD.into()), mod_api::PayloadBytes(encode_act(a)));
    }
}

const W: f32 = 250.0;
const H: f32 = 206.0;
const PAD: f32 = 10.0;
const TILE_W: f32 = 112.0;
const TILE_H: f32 = 22.0;
const GAP: f32 = 6.0;
const ROWS: usize = 4;
const COLS: usize = 2;
const LIST_Y: f32 = 80.0;

fn origin(rect: [f32; 4]) -> [f32; 2] {
    [(rect[0] + (rect[2] - W) / 2.0).round(), (rect[1] + (rect[3] - H) / 2.0).round()]
}

/// The tiles shown and their places, from row `first`.
fn places(o: [f32; 2], n: usize, first: usize) -> Vec<([f32; 4], usize)> {
    (first * COLS..n.min((first + ROWS) * COLS))
        .map(|i| {
            let (row, col) = (i / COLS - first, i % COLS);
            ([o[0] + PAD + col as f32 * (TILE_W + GAP), o[1] + LIST_Y + row as f32 * (TILE_H + 5.0), TILE_W, TILE_H], i)
        })
        .collect()
}

fn first_row() -> usize {
    FIRST_ROW.lock().map(|f| *f).unwrap_or(0)
}

/// How far apart two places are, in blocks.
fn distance(a: [i32; 3], b: [i32; 3]) -> u32 {
    (0..3).map(|i| f64::from(a[i] - b[i]).powi(2)).sum::<f64>().sqrt().round() as u32
}

pub fn draw(host: &dyn ClientHost, d: &mut dyn DrawContext, rect: [f32; 4], mouse: [f32; 2]) {
    let Some(v) = VIEW.lock().ok().and_then(|v| v.clone()) else { return };
    let o = origin(rect);
    let wide = W - 2.0 * PAD;
    frame(d, [o[0], o[1], W, H], PANEL, EDGE);
    centred(d, "Faith Shrine", [o[0], o[1] + 6.0, W, 10.0], GOLD);
    d.fill([o[0] + PAD, o[1] + 20.0, wide, 1.0], EDGE);
    item(host, d, crate::shrine::FAITH_POINT, o[0] + PAD, o[1] + 25.0, 16.0);
    d.text(&format!("Your faith: {} / {} {UNIT}", grouped(v.faith), grouped(v.cap)), [o[0] + PAD + 20.0, o[1] + 25.0], WHITE, false);
    let joined = v.tiles.iter().any(|t| t.kind == Kind::Shrine && t.on);
    let (line, colour) = match (v.source, joined) {
        (true, _) => ("In your Faith Altar: it sends to the shrines you join", GREEN),
        (false, true) => ("Joined to your altar's shrine", GREEN),
        (false, false) => ("Join it to a shrine that stands in your Faith Altar", GREY),
    };
    let line = fit(&*d, line, wide - 20.0);
    d.text(&line, [o[0] + PAD + 20.0, o[1] + 35.0], colour, false);
    let cost = if v.source && v.upkeep > 0 {
        format!("{} far: {} {UNIT} every {} minutes", v.upkeep, v.upkeep, UPKEEP_SECONDS / 60)
    } else {
        format!("A far shrine costs 1 {UNIT} every {} minutes", UPKEEP_SECONDS / 60)
    };
    let cost = fit(&*d, &cost, wide);
    d.text(&cost, [o[0] + PAD, o[1] + 49.0], if v.faith == 0 { RED } else { GREY }, false);
    let title = fit(&*d, &format!("Click to join or part (controllers within {REACH} blocks)"), wide - 12.0);
    d.text(&title, [o[0] + PAD, o[1] + LIST_Y - 14.0], PURPLE, false);
    if v.tiles.is_empty() {
        centred(d, "No other shrine of yours, controller or connector here", [o[0], o[1] + LIST_Y + 30.0, W, 10.0], GREY);
    }
    let rows = v.tiles.len().div_ceil(COLS);
    let first = first_row().min(rows.saturating_sub(ROWS));
    for (r, i) in places(o, v.tiles.len(), first) {
        let t = &v.tiles[i];
        let edge = match (t.on, t.up) {
            (true, true) => GREEN,
            (true, false) => RED,
            _ => EDGE,
        };
        frame(d, r, if inside(r, mouse) { TILE_HOVER } else { TILE }, edge);
        item(host, d, t.kind.icon(), r[0] + 2.0, r[1] + 3.0, 16.0);
        d.text(&format!("{} {}m", t.kind.name(), distance(v.pos, t.pos)), [r[0] + 21.0, r[1] + 3.0], if t.on { WHITE } else { GREY }, false);
        let at = fit(&*d, &format!("{} {} {}", t.pos[0], t.pos[1], t.pos[2]), r[2] - 23.0);
        d.text(&at, [r[0] + 21.0, r[1] + 12.0], GREY, false);
    }
    if rows > ROWS {
        centred(d, &format!("Scroll: {} of {}", first + 1, rows - ROWS + 1), [o[0], o[1] + H - 13.0, W, 10.0], PURPLE);
    }
}

pub fn pressed(rect: [f32; 4], mouse: [f32; 2], button: i32) {
    let Some(mut v) = VIEW.lock().ok().and_then(|v| v.clone()) else { return };
    let first = first_row().min(v.tiles.len().div_ceil(COLS).saturating_sub(ROWS));
    let Some((_, i)) = places(origin(rect), v.tiles.len(), first).into_iter().find(|(r, _)| button == 0 && inside(*r, mouse)) else { return };
    let t = &mut v.tiles[i];
    act(Act::Toggle(t.kind, t.pos));
    t.on = !t.on;
    if let Ok(mut view) = VIEW.lock() {
        *view = Some(v);
    }
}

pub fn scrolled(by: f64) {
    let n = VIEW.lock().ok().and_then(|v| v.as_ref().map(|v| v.tiles.len())).unwrap_or(0);
    if let Ok(mut f) = FIRST_ROW.lock() {
        *f = if by > 0.0 { f.saturating_sub(1) } else { (*f + 1).min(n.div_ceil(COLS).saturating_sub(ROWS)) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn views_and_acts_are_kept_as_sent() {
        let tile = |kind, on, up| Tile { kind, pos: [-3, 64, 1_000_000], on, up };
        let v = View {
            pos: [1, -60, 3],
            source: true,
            cap: 100_300,
            faith: 12_345,
            upkeep: 2,
            tiles: vec![tile(Kind::Shrine, true, false), tile(Kind::Controller, false, true), tile(Kind::Connector, true, true)],
        };
        assert_eq!(decode_view(&encode_view(&v)), Some(v));
        assert_eq!(decode_view(&[0; 26]), None);
        for a in [Act::Closed, Act::Toggle(Kind::Shrine, [1, 2, -3]), Act::Toggle(Kind::Connector, [0, 0, 0])] {
            assert_eq!(decode_act(&encode_act(a)), Some(a));
        }
        assert_eq!(decode_act(&[9; 13]), None);
    }

    #[test]
    fn the_tiles_stay_inside_the_panel() {
        for (r, _) in places([0.0, 0.0], 50, 3) {
            assert!(r[0] >= PAD && r[0] + r[2] <= W - PAD && r[1] + r[3] <= H - 14.0);
        }
        assert_eq!(places([0.0, 0.0], 50, 3).len(), ROWS * COLS);
        assert_eq!(places([0.0, 0.0], 3, 0).len(), 3);
    }
}
