//! The Faith Altar's screen, drawn as the mod's own screen in the style of Yukari Gaps' (a dark
//! purple panel, tiles that light up, a scrolled list): your faith, whom you're sending to, the
//! players online as tiles to pick, the rate, and Send / Stop.
//!
//! The server keeps what the screen shows and sends it whenever it changes and each second
//! ([`VIEW_PAYLOAD`]); the screen's clicks go back as acts ([`ACT_PAYLOAD`]): pick a player, set
//! the rate, Send or Stop, and closed.

use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};

use mod_api::{ClientHost, DrawContext, Identifier, ItemStack};

use crate::shrine::{BASE_PER_MINUTE, FE_WORTH, REFUND_EACH, SEND_RATE, UNIT, grouped};

pub const VIEW_PAYLOAD: &str = "kappa_tech:altar_view";
pub const ACT_PAYLOAD: &str = "kappa_tech:altar_act";
const MOD_ID: &str = "kappa_tech";

// ---- What the screen shows, and its acts, as bytes ----

#[derive(Clone, Debug, Default, PartialEq)]
pub struct View {
    pub faith: u64,
    /// How much the pool holds.
    pub cap: u64,
    pub rate: u64,
    /// The rate and the name of whom you're sending to.
    pub sending: Option<(u64, String)>,
    pub picked: Option<u128>,
    /// Everyone else online, by name.
    pub players: Vec<(u128, String)>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Act {
    Pick(u128),
    Rate(u64),
    /// Send to the picked player, or stop sending.
    Go,
    Closed,
}

const MAX_PLAYERS: usize = 200;
const NAME_MAX: usize = 64;

fn put_str(out: &mut Vec<u8>, s: &str) {
    let b = &s.as_bytes()[..s.len().min(NAME_MAX)];
    out.push(b.len() as u8);
    out.extend_from_slice(b);
}

struct Reader<'a>(&'a [u8]);

impl Reader<'_> {
    fn take(&mut self, n: usize) -> Option<&[u8]> {
        if self.0.len() < n {
            return None;
        }
        let (a, b) = self.0.split_at(n);
        self.0 = b;
        Some(a)
    }
    fn u8(&mut self) -> Option<u8> {
        self.take(1).map(|b| b[0])
    }
    fn u64(&mut self) -> Option<u64> {
        self.take(8).map(|b| u64::from_le_bytes(b.try_into().unwrap_or_default()))
    }
    fn u128(&mut self) -> Option<u128> {
        self.take(16).map(|b| u128::from_le_bytes(b.try_into().unwrap_or_default()))
    }
    fn str(&mut self) -> Option<String> {
        let n = usize::from(self.u8()?);
        self.take(n).map(|b| String::from_utf8_lossy(b).into_owned())
    }
}

pub fn encode_view(v: &View) -> Vec<u8> {
    let mut out = Vec::new();
    out.extend_from_slice(&v.faith.to_le_bytes());
    out.extend_from_slice(&v.cap.to_le_bytes());
    out.extend_from_slice(&v.rate.to_le_bytes());
    match &v.sending {
        Some((rate, name)) => {
            out.push(1);
            out.extend_from_slice(&rate.to_le_bytes());
            put_str(&mut out, name);
        }
        None => out.push(0),
    }
    match v.picked {
        Some(u) => {
            out.push(1);
            out.extend_from_slice(&u.to_le_bytes());
        }
        None => out.push(0),
    }
    let players = &v.players[..v.players.len().min(MAX_PLAYERS)];
    out.push(players.len() as u8);
    for (u, name) in players {
        out.extend_from_slice(&u.to_le_bytes());
        put_str(&mut out, name);
    }
    out
}

pub fn decode_view(bytes: &[u8]) -> Option<View> {
    let mut r = Reader(bytes);
    let faith = r.u64()?;
    let cap = r.u64()?;
    let rate = r.u64()?;
    let sending = match r.u8()? {
        0 => None,
        _ => Some((r.u64()?, r.str()?)),
    };
    let picked = match r.u8()? {
        0 => None,
        _ => Some(r.u128()?),
    };
    let n = usize::from(r.u8()?);
    let mut players = Vec::with_capacity(n);
    for _ in 0..n {
        players.push((r.u128()?, r.str()?));
    }
    Some(View { faith, cap, rate, sending, picked, players })
}

pub fn encode_act(a: Act) -> Vec<u8> {
    match a {
        Act::Pick(u) => [&[1u8][..], &u.to_le_bytes()].concat(),
        Act::Rate(r) => [&[2u8][..], &r.to_le_bytes()].concat(),
        Act::Go => vec![3],
        Act::Closed => vec![4],
    }
}

pub fn decode_act(bytes: &[u8]) -> Option<Act> {
    let mut r = Reader(bytes);
    Some(match r.u8()? {
        1 => Act::Pick(r.u128()?),
        2 => Act::Rate(r.u64()?),
        3 => Act::Go,
        4 => Act::Closed,
        _ => return None,
    })
}

// ---- The client ----

static VIEW: Mutex<Option<View>> = Mutex::new(None);
static WANT_OPEN: AtomicBool = AtomicBool::new(false);
static OPEN: AtomicBool = AtomicBool::new(false);
/// Ticks since the screen was opened: a moment's grace before it counts as closed.
static AGE: AtomicU32 = AtomicU32::new(0);
static FIRST_ROW: Mutex<usize> = Mutex::new(0);
static OUTBOX: Mutex<Vec<Act>> = Mutex::new(Vec::new());

/// Whether the mod's screen is the altar's (not the Kappa Guide).
pub fn is_open() -> bool {
    OPEN.load(Ordering::Relaxed)
}

/// The Kappa Guide takes the mod's screen.
pub fn forget() {
    OPEN.store(false, Ordering::Relaxed);
    WANT_OPEN.store(false, Ordering::Relaxed);
}

pub fn ours(host: &dyn ClientHost, screen: &mod_api::ScreenView<'_>) -> bool {
    is_open() && screen.id == "mod" && host.mod_screen() == Some(MOD_ID)
}

/// From the server: what to show, and opening the screen if it isn't up.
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
        crate::face_screen::forget();
        crate::shrine_screen::forget();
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

// ---- Layout (Yukari Gaps' colours) ----

const W: f32 = 250.0;
const H: f32 = 206.0;
const PAD: f32 = 10.0;
const TILE_W: f32 = 112.0;
const TILE_H: f32 = 20.0;
const GAP: f32 = 6.0;
const LIST_ROWS: usize = 3;
const COLS: usize = 2;

pub const PANEL: u32 = 0xF01A_1024;
pub const EDGE: u32 = 0xFF8A_4FC4;
pub const TILE: u32 = 0xFF2C_1E3A;
pub const TILE_HOVER: u32 = 0xFF4A_3363;
pub const WHITE: u32 = 0xFFFF_FFFF;
pub const GREY: u32 = 0xFFA0_A0A0;
pub const GOLD: u32 = 0xFFFF_C84A;
pub const PURPLE: u32 = 0xFFD8_A8FF;
pub const GREEN: u32 = 0xFF7C_FF7C;
pub const RED: u32 = 0xFFFF_6A6A;

fn origin(rect: [f32; 4]) -> [f32; 2] {
    [(rect[0] + (rect[2] - W) / 2.0).round(), (rect[1] + (rect[3] - H) / 2.0).round()]
}

pub fn inside(r: [f32; 4], p: [f32; 2]) -> bool {
    p[0] >= r[0] && p[0] < r[0] + r[2] && p[1] >= r[1] && p[1] < r[1] + r[3]
}

/// What a spot on the screen does.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Hit {
    Player(usize),
    Rate(i64),
    Go,
    Up,
    Down,
}

fn list_top(o: [f32; 2]) -> f32 {
    o[1] + 74.0
}

fn rate_y(o: [f32; 2]) -> f32 {
    list_top(o) + LIST_ROWS as f32 * (TILE_H + 4.0) + 8.0
}

const RATE_STEPS: [(i64, &str, f32); 4] = [(-10, "-10", 0.0), (-1, "-1", 28.0), (1, "+1", W - 2.0 * PAD - 50.0), (10, "+10", W - 2.0 * PAD - 22.0)];

fn areas(o: [f32; 2], v: &View, first_row: usize) -> Vec<([f32; 4], Hit)> {
    let mut out = Vec::new();
    let top = list_top(o);
    for row in 0..LIST_ROWS {
        for col in 0..COLS {
            let i = (first_row + row) * COLS + col;
            if i >= v.players.len() {
                continue;
            }
            let x = o[0] + PAD + col as f32 * (TILE_W + GAP);
            let y = top + row as f32 * (TILE_H + 4.0);
            out.push(([x, y, TILE_W, TILE_H], Hit::Player(i)));
        }
    }
    let rows = v.players.len().div_ceil(COLS);
    if rows > LIST_ROWS {
        out.push(([o[0] + W - PAD - 6.0, top - 12.0, 8.0, 10.0], Hit::Up));
        out.push(([o[0] + W - PAD - 6.0, top + LIST_ROWS as f32 * (TILE_H + 4.0) - 4.0, 8.0, 10.0], Hit::Down));
    }
    let ry = rate_y(o);
    for (step, _, x) in RATE_STEPS {
        out.push(([o[0] + PAD + x, ry, 22.0, 16.0], Hit::Rate(step)));
    }
    out.push(([o[0] + PAD, o[1] + H - PAD - 22.0, W - 2.0 * PAD, 22.0], Hit::Go));
    out
}

pub fn item(host: &dyn ClientHost, d: &mut dyn DrawContext, id: &str, x: f32, y: f32, size: f32) {
    let Some(key) = Identifier::parse(id).ok().and_then(|i| host.item_key(&i)) else { return };
    if let Some(stack) = ItemStack::new(key, 1) {
        d.item_stack(&stack, [x, y], size);
    }
}

pub fn frame(d: &mut dyn DrawContext, r: [f32; 4], fill: u32, edge: u32) {
    d.fill([r[0] - 1.0, r[1] - 1.0, r[2] + 2.0, r[3] + 2.0], edge);
    d.fill(r, fill);
}

pub fn centred(d: &mut dyn DrawContext, text: &str, r: [f32; 4], argb: u32) {
    let tw = d.text_width(text);
    d.text(text, [(r[0] + (r[2] - tw) / 2.0).round(), (r[1] + (r[3] - 8.0) / 2.0).round()], argb, false);
}

pub fn fit(d: &dyn DrawContext, text: &str, width: f32) -> String {
    if d.text_width(text) <= width {
        return text.to_owned();
    }
    let mut s: String = text.to_owned();
    while !s.is_empty() && d.text_width(&format!("{s}…")) > width {
        s.pop();
    }
    format!("{s}…")
}

fn first_row() -> usize {
    FIRST_ROW.lock().map(|f| *f).unwrap_or(0)
}

pub fn draw(host: &dyn ClientHost, d: &mut dyn DrawContext, rect: [f32; 4], mouse: [f32; 2]) {
    let Some(v) = VIEW.lock().ok().and_then(|v| v.clone()) else { return };
    let o = origin(rect);
    frame(d, [o[0], o[1], W, H], PANEL, EDGE);
    centred(d, "Faith Altar", [o[0], o[1] + 6.0, W, 10.0], GOLD);
    d.fill([o[0] + PAD, o[1] + 20.0, W - 2.0 * PAD, 1.0], EDGE);

    item(host, d, crate::shrine::FAITH_POINT, o[0] + PAD, o[1] + 26.0, 16.0);
    d.text(&format!("Your faith: {} / {} {UNIT}", grouped(v.faith), grouped(v.cap)), [o[0] + PAD + 20.0, o[1] + 26.0], WHITE, false);
    let over = v.faith >= v.cap + REFUND_EACH;
    let (line, colour) = if over {
        ("Over the cap: sneak + right-click here for points".to_owned(), GOLD)
    } else if v.faith >= v.cap {
        ("Full: a Faith Shrine near your altar makes room".to_owned(), GOLD)
    } else {
        (format!("Your altars gather {BASE_PER_MINUTE} {UNIT} a minute"), GREY)
    };
    let line = fit(&*d, &line, W - 2.0 * PAD - 20.0);
    d.text(&line, [o[0] + PAD + 20.0, o[1] + 36.0], colour, false);
    let (status, colour) = match &v.sending {
        Some((rate, name)) => (format!("Sending {rate} {UNIT} every 5 ticks to {name}"), GREEN),
        None => (format!("Not sending · 1 {UNIT} is worth about {FE_WORTH} FE"), GREY),
    };
    let status = fit(&*d, &status, W - 2.0 * PAD);
    d.text(&status, [o[0] + PAD, o[1] + 48.0], colour, false);

    let top = list_top(o);
    d.text("Send to", [o[0] + PAD, top - 12.0], PURPLE, false);
    let first = first_row();
    let hits = areas(o, &v, first);
    if v.players.is_empty() {
        centred(d, "No one else is online", [o[0], top + 20.0, W, 10.0], GREY);
    }
    for (r, hit) in &hits {
        let hot = inside(*r, mouse);
        match *hit {
            Hit::Player(i) => {
                let (u, name) = &v.players[i];
                let picked = v.picked == Some(*u);
                frame(d, *r, if hot { TILE_HOVER } else { TILE }, if picked { GOLD } else { EDGE });
                item(host, d, "minecraft:player_head", r[0] + 2.0, r[1] + 2.0, 16.0);
                let name = fit(&*d, name, r[2] - 24.0);
                d.text(&name, [r[0] + 21.0, r[1] + 6.0], if picked { GOLD } else { WHITE }, false);
            }
            Hit::Up => centred(d, "▲", *r, if hot { WHITE } else { PURPLE }),
            Hit::Down => centred(d, "▼", *r, if hot { WHITE } else { PURPLE }),
            Hit::Rate(step) => {
                let label = RATE_STEPS.iter().find(|s| s.0 == step).map_or("", |s| s.1);
                frame(d, *r, if hot { TILE_HOVER } else { TILE }, EDGE);
                centred(d, label, *r, if step < 0 { RED } else { GREEN });
            }
            Hit::Go => {
                let picked_name = v.picked.and_then(|p| v.players.iter().find(|(u, _)| *u == p)).map(|(_, n)| n.clone());
                let (label, colour, live) = match (&v.sending, picked_name) {
                    (Some(_), _) => ("Stop sending".to_owned(), RED, true),
                    (None, Some(n)) => (format!("Send to {n}"), GREEN, true),
                    (None, None) => ("Pick a player first".to_owned(), GREY, false),
                };
                frame(d, *r, if hot && live { TILE_HOVER } else { TILE }, if live { EDGE } else { 0xFF44_3355 });
                let label = fit(&*d, &label, r[2] - 8.0);
                centred(d, &label, *r, colour);
            }
        }
    }
    let ry = rate_y(o);
    centred(
        d,
        &format!("Rate: {} {UNIT} / 5 ticks", v.rate),
        [o[0] + PAD + 50.0, ry, W - 2.0 * PAD - 100.0, 16.0],
        GOLD,
    );
    d.text(&format!("{} to {}", SEND_RATE.0, SEND_RATE.1), [o[0] + PAD, ry + 19.0], GREY, false);
}

pub fn pressed(rect: [f32; 4], mouse: [f32; 2], button: i32) {
    if button != 0 {
        return;
    }
    let Some(mut v) = VIEW.lock().ok().and_then(|v| v.clone()) else { return };
    let o = origin(rect);
    let first = first_row();
    let Some((_, hit)) = areas(o, &v, first).into_iter().find(|(r, _)| inside(*r, mouse)) else { return };
    match hit {
        Hit::Player(i) => {
            let u = v.players[i].0;
            v.picked = Some(u);
            act(Act::Pick(u));
        }
        Hit::Rate(step) => {
            let rate = (v.rate as i64 + step).clamp(SEND_RATE.0 as i64, SEND_RATE.1 as i64) as u64;
            v.rate = rate;
            act(Act::Rate(rate));
        }
        Hit::Go => {
            if v.sending.is_some() || v.picked.is_some() {
                act(Act::Go);
            }
        }
        Hit::Up => scroll(-1, v.players.len()),
        Hit::Down => scroll(1, v.players.len()),
    }
    if let Ok(mut view) = VIEW.lock() {
        *view = Some(v);
    }
}

fn scroll(by: i64, players: usize) {
    let rows = players.div_ceil(COLS);
    let most = rows.saturating_sub(LIST_ROWS);
    if let Ok(mut f) = FIRST_ROW.lock() {
        *f = (*f as i64 + by).clamp(0, most as i64) as usize;
    }
}

pub fn scrolled(by: f64) {
    let players = VIEW.lock().ok().and_then(|v| v.as_ref().map(|v| v.players.len())).unwrap_or(0);
    scroll(if by > 0.0 { -1 } else { 1 }, players);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn views_and_acts_are_kept_as_sent() {
        let v = View {
            faith: 1_234_567,
            cap: 100_300,
            rate: 12,
            sending: Some((12, "Reimu".into())),
            picked: Some(u128::MAX - 3),
            players: vec![(5, "Marisa".into()), (u128::MAX - 3, "Reimu".into())],
        };
        assert_eq!(decode_view(&encode_view(&v)), Some(v));
        assert_eq!(decode_view(&encode_view(&View::default())), Some(View::default()));
        for a in [Act::Pick(77), Act::Rate(50), Act::Go, Act::Closed] {
            assert_eq!(decode_act(&encode_act(a)), Some(a));
        }
        assert_eq!(decode_act(&[9]), None);
        assert_eq!(decode_view(&[1, 2, 3]), None);
    }

    #[test]
    fn every_button_fits_on_the_panel() {
        let v = View { players: (0..9).map(|i| (i, format!("P{i}"))).collect(), ..View::default() };
        for (r, _) in areas([0.0, 0.0], &v, 0) {
            assert!(r[0] >= 0.0 && r[1] >= 0.0 && r[0] + r[2] <= W && r[1] + r[3] <= H, "{r:?}");
        }
    }
}
