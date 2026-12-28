//! The face menu's screen, after Mekanism's side configuration: shift-right-click any block's face
//! with the Kappa Wrench and this opens for that face (`faces.rs` keeps the settings).
//!
//! - Mode: Normal, No pipes (no pipe joins this face), Auto-empty (pipes here pull out of it) or
//!   Fill (pipes here put into it).
//! - Takes: Items, Gases, Liquids, Power. A pipe of a kind the face doesn't take won't join it.
//! - Set items: up to nine. A Universal pipe's Fill face takes these from the racks, and an
//!   Auto-empty face sends only these (none set: anything).
//!
//! - Send from the network: on a Universal Controller's pipes, the racks' items. A click sends a
//!   stack of one into this face, a right-click one; the wheel or the arrows page through them.
//!
//! The server sends what to show ([`VIEW_PAYLOAD`]) and the clicks go back as acts ([`ACT_PAYLOAD`]).

use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicUsize, Ordering};

use mod_api::{ClientHost, DrawContext, Identifier, ItemStack};

pub const VIEW_PAYLOAD: &str = "kappa_tech:face_view";
pub const ACT_PAYLOAD: &str = "kappa_tech:face_act";
const MOD_ID: &str = "kappa_tech";

pub const MODES: [&str; 4] = ["Normal", "No pipes", "Auto-empty", "Fill"];
pub const MODE_LINES: [&str; 4] = [
    "Pipes join as usual",
    "No pipe joins this face",
    "Pipes here pull out of it",
    "Pipes here put into it",
];
pub const TAKES: [(u8, &str); 4] = [(1, "Items"), (2, "Gases"), (4, "Liquids"), (8, "Power")];
pub const FACES: [&str; 6] = ["Bottom", "Top", "North", "South", "West", "East"];
pub const MAX_SET: usize = 9;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct View {
    pub title: String,
    pub face: u8,
    pub mode: u8,
    pub takes: u8,
    pub items: Vec<String>,
    pub held: String,
    /// Whether a controller's universal pipes reach this block, with racks behind it.
    pub linked: bool,
    /// The racks' items, most first.
    pub network: Vec<(String, u64)>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Act {
    Mode(u8),
    Toggle(u8),
    AddHeld,
    Remove(u8),
    Closed,
    /// An item sent from the racks into this face: a stack, or one.
    Send(String, bool),
}

/// The most kinds a view carries.
pub const MAX_LISTED: usize = 135;

const STR_MAX: usize = 96;

fn put_str(out: &mut Vec<u8>, s: &str) {
    let mut n = s.len().min(STR_MAX);
    while !s.is_char_boundary(n) {
        n -= 1;
    }
    out.push(n as u8);
    out.extend_from_slice(&s.as_bytes()[..n]);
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
    fn str(&mut self) -> Option<String> {
        let n = usize::from(self.u8()?);
        self.take(n).map(|b| String::from_utf8_lossy(b).into_owned())
    }
}

pub fn encode_view(v: &View) -> Vec<u8> {
    let mut out = Vec::new();
    put_str(&mut out, &v.title);
    out.extend_from_slice(&[v.face, v.mode, v.takes]);
    let items = &v.items[..v.items.len().min(MAX_SET)];
    out.push(items.len() as u8);
    for i in items {
        put_str(&mut out, i);
    }
    put_str(&mut out, &v.held);
    out.push(u8::from(v.linked));
    let listed = &v.network[..v.network.len().min(MAX_LISTED)];
    out.push(listed.len() as u8);
    for (id, n) in listed {
        put_str(&mut out, id);
        out.extend_from_slice(&n.to_le_bytes());
    }
    out
}

pub fn decode_view(bytes: &[u8]) -> Option<View> {
    let mut r = Reader(bytes);
    let title = r.str()?;
    let (face, mode, takes) = (r.u8()?, r.u8()?, r.u8()?);
    let n = usize::from(r.u8()?).min(MAX_SET);
    let mut items = Vec::with_capacity(n);
    for _ in 0..n {
        items.push(r.str()?);
    }
    let held = r.str()?;
    let linked = r.u8()? != 0;
    let n = usize::from(r.u8()?).min(MAX_LISTED);
    let mut network = Vec::with_capacity(n);
    for _ in 0..n {
        let id = r.str()?;
        let count = u64::from_le_bytes(r.take(8)?.try_into().ok()?);
        network.push((id, count));
    }
    Some(View { title, face, mode, takes, items, held, linked, network })
}

pub fn encode_act(a: &Act) -> Vec<u8> {
    match a {
        Act::Mode(m) => vec![1, *m],
        Act::Toggle(b) => vec![2, *b],
        Act::AddHeld => vec![3],
        Act::Remove(i) => vec![4, *i],
        Act::Closed => vec![5],
        Act::Send(id, one) => {
            let mut out = vec![6, u8::from(*one)];
            put_str(&mut out, id);
            out
        }
    }
}

pub fn decode_act(bytes: &[u8]) -> Option<Act> {
    let mut r = Reader(bytes);
    Some(match r.u8()? {
        1 => Act::Mode(r.u8()?),
        2 => Act::Toggle(r.u8()?),
        3 => Act::AddHeld,
        4 => Act::Remove(r.u8()?),
        5 => Act::Closed,
        6 => {
            let one = r.u8()? != 0;
            Act::Send(r.str()?, one)
        }
        _ => return None,
    })
}

// ---- The client ----

static VIEW: Mutex<Option<View>> = Mutex::new(None);
static WANT_OPEN: AtomicBool = AtomicBool::new(false);
static OPEN: AtomicBool = AtomicBool::new(false);
static AGE: AtomicU32 = AtomicU32::new(0);
static OUTBOX: Mutex<Vec<Act>> = Mutex::new(Vec::new());
/// The page of the network's items shown.
static PAGE: AtomicUsize = AtomicUsize::new(0);

pub fn is_open() -> bool {
    OPEN.load(Ordering::Relaxed)
}

/// Another of the mod's screens takes over.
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
        crate::shrine_screen::forget();
        if host.mod_screen() != Some(MOD_ID) {
            host.mod_screen_open(MOD_ID);
        }
        OPEN.store(true, Ordering::Relaxed);
        AGE.store(0, Ordering::Relaxed);
        PAGE.store(0, Ordering::Relaxed);
    }
    let acts: Vec<Act> = OUTBOX.lock().map(|mut o| std::mem::take(&mut *o)).unwrap_or_default();
    for a in acts {
        let _ = host.send_payload_to_server(&mod_api::PayloadId(ACT_PAYLOAD.into()), mod_api::PayloadBytes(encode_act(&a)));
    }
}

// ---- Layout: the game's grey panel, as Mekanism's ----

const W: f32 = 200.0;
const H: f32 = 246.0;
const PAD: f32 = 8.0;
const PANEL: u32 = 0xFFC6_C6C6;
const LIGHT: u32 = 0xFFFF_FFFF;
const DARK: u32 = 0xFF55_5555;
const BUTTON: u32 = 0xFF8B_8B8B;
const BUTTON_HOT: u32 = 0xFF7E_88BF;
const ON: u32 = 0xFF3C_8C3C;
const TEXT: u32 = 0xFF40_4040;
const WHITE: u32 = 0xFFFF_FFFF;
const SLOT: u32 = 0xFF8B_8B8B;

#[derive(Clone, Copy, Debug, PartialEq)]
enum Hit {
    Mode(u8),
    Toggle(u8),
    Slot(u8),
    AddHeld,
    Net(u8),
    Up,
    Down,
}

fn origin(rect: [f32; 4]) -> [f32; 2] {
    [(rect[0] + (rect[2] - W) / 2.0).round(), (rect[1] + (rect[3] - H) / 2.0).round()]
}

fn inside(r: [f32; 4], p: [f32; 2]) -> bool {
    p[0] >= r[0] && p[0] < r[0] + r[2] && p[1] >= r[1] && p[1] < r[1] + r[3]
}

const MODE_Y: f32 = 22.0;
const TAKES_Y: f32 = 92.0;
const SET_Y: f32 = 124.0;
const ADD_Y: f32 = 148.0;
const NET_Y: f32 = 182.0;
const NET_COLS: usize = 9;
const NET_ROWS: usize = 3;
const PER_PAGE: usize = NET_COLS * NET_ROWS;

fn pages(n: usize) -> usize {
    n.div_ceil(PER_PAGE).max(1)
}

fn areas(o: [f32; 2]) -> Vec<([f32; 4], Hit)> {
    let mut out = Vec::new();
    let half = (W - 2.0 * PAD - 4.0) / 2.0;
    for m in 0..4u8 {
        let x = o[0] + PAD + f32::from(m % 2) * (half + 4.0);
        let y = o[1] + MODE_Y + f32::from(m / 2) * 22.0;
        out.push(([x, y, half, 18.0], Hit::Mode(m)));
    }
    let quarter = (W - 2.0 * PAD - 12.0) / 4.0;
    for (k, (bit, _)) in TAKES.iter().enumerate() {
        out.push(([o[0] + PAD + k as f32 * (quarter + 4.0), o[1] + TAKES_Y, quarter, 16.0], Hit::Toggle(*bit)));
    }
    for s in 0..MAX_SET as u8 {
        out.push(([o[0] + PAD + 11.0 + f32::from(s) * 18.0, o[1] + SET_Y, 18.0, 18.0], Hit::Slot(s)));
    }
    out.push(([o[0] + PAD, o[1] + ADD_Y, W - 2.0 * PAD, 16.0], Hit::AddHeld));
    for k in 0..PER_PAGE {
        let (c, r) = ((k % NET_COLS) as f32, (k / NET_COLS) as f32);
        out.push(([o[0] + PAD + 11.0 + c * 18.0, o[1] + NET_Y + r * 18.0, 18.0, 18.0], Hit::Net(k as u8)));
    }
    let bx = o[0] + PAD + 11.0 + NET_COLS as f32 * 18.0 + 2.0;
    out.push(([bx, o[1] + NET_Y, 9.0, 26.0], Hit::Up));
    out.push(([bx, o[1] + NET_Y + 28.0, 9.0, 26.0], Hit::Down));
    out
}

fn panel(d: &mut dyn DrawContext, r: [f32; 4]) {
    d.fill([r[0] - 1.0, r[1] - 1.0, r[2] + 2.0, r[3] + 2.0], 0xFF00_0000);
    d.fill(r, LIGHT);
    d.fill([r[0] + 2.0, r[1] + 2.0, r[2] - 2.0, r[3] - 2.0], DARK);
    d.fill([r[0] + 2.0, r[1] + 2.0, r[2] - 4.0, r[3] - 4.0], PANEL);
}

fn button(d: &mut dyn DrawContext, r: [f32; 4], fill: u32) {
    d.fill([r[0], r[1], r[2], r[3]], 0xFF00_0000);
    d.fill([r[0] + 1.0, r[1] + 1.0, r[2] - 2.0, r[3] - 2.0], fill);
    d.fill([r[0] + 1.0, r[1] + 1.0, r[2] - 2.0, 1.0], 0x40FF_FFFF);
}

fn centred(d: &mut dyn DrawContext, text: &str, r: [f32; 4], argb: u32, shadow: bool) {
    let tw = d.text_width(text);
    d.text(text, [(r[0] + (r[2] - tw) / 2.0).round(), (r[1] + (r[3] - 8.0) / 2.0).round()], argb, shadow);
}

fn fit(d: &dyn DrawContext, text: &str, width: f32) -> String {
    if d.text_width(text) <= width {
        return text.to_owned();
    }
    let mut s: String = text.to_owned();
    while !s.is_empty() && d.text_width(&format!("{s}…")) > width {
        s.pop();
    }
    format!("{s}…")
}

fn item(host: &dyn ClientHost, d: &mut dyn DrawContext, id: &str, x: f32, y: f32) {
    let Some(key) = Identifier::parse(id).ok().and_then(|i| host.item_key(&i)) else { return };
    if let Some(stack) = ItemStack::new(key, 1) {
        d.item_stack(&stack, [x, y], 16.0);
    }
}

fn item_counted(host: &dyn ClientHost, d: &mut dyn DrawContext, id: &str, count: u64, x: f32, y: f32) {
    let Some(key) = Identifier::parse(id).ok().and_then(|i| host.item_key(&i)) else { return };
    if let Some(stack) = ItemStack::new(key, 1) {
        let label = (count > 1).then(|| crate::terminal::short_count(count));
        d.gui_draw_item_with(&stack, [x, y], label.as_deref());
    }
}

fn name_of(id: &str) -> String {
    crate::pipes::title(id)
}

pub fn draw(host: &dyn ClientHost, d: &mut dyn DrawContext, rect: [f32; 4], mouse: [f32; 2]) {
    let Some(v) = VIEW.lock().ok().and_then(|v| v.clone()) else { return };
    let o = origin(rect);
    let page = PAGE.load(Ordering::Relaxed).min(pages(v.network.len()) - 1);
    panel(d, [o[0], o[1], W, H]);
    let face = FACES.get(usize::from(v.face)).copied().unwrap_or("");
    let title = fit(&*d, &format!("{} · {face} face", v.title), W - 2.0 * PAD);
    centred(d, &title, [o[0], o[1] + 7.0, W, 8.0], TEXT, false);
    let mut tip: Option<String> = None;
    for (r, hit) in areas(o) {
        let hot = inside(r, mouse);
        match hit {
            Hit::Mode(m) => {
                let on = v.mode == m;
                button(d, r, if on { ON } else if hot { BUTTON_HOT } else { BUTTON });
                centred(d, MODES[usize::from(m)], r, WHITE, true);
            }
            Hit::Toggle(bit) => {
                let on = v.takes & bit != 0;
                button(d, r, if on { ON } else if hot { BUTTON_HOT } else { BUTTON });
                let name = TAKES.iter().find(|t| t.0 == bit).map_or("", |t| t.1);
                centred(d, name, r, if on { WHITE } else { 0xFFC0_C0C0 }, true);
            }
            Hit::Slot(s) => {
                d.fill(r, 0xFF37_3737);
                d.fill([r[0] + 1.0, r[1] + 1.0, r[2] - 1.0, r[3] - 1.0], LIGHT);
                d.fill([r[0] + 1.0, r[1] + 1.0, r[2] - 2.0, r[3] - 2.0], SLOT);
                if let Some(id) = v.items.get(usize::from(s)) {
                    item(host, d, id, r[0] + 1.0, r[1] + 1.0);
                    if hot {
                        d.fill([r[0] + 1.0, r[1] + 1.0, 16.0, 16.0], 0x80FF_FFFF);
                        tip = Some(format!("{} · click to take it off", name_of(id)));
                    }
                }
            }
            Hit::AddHeld => {
                let live = !v.held.is_empty() && v.items.len() < MAX_SET && !v.items.contains(&v.held);
                button(d, r, if live && hot { BUTTON_HOT } else { BUTTON });
                let label = if v.held.is_empty() {
                    "Hold an item in your offhand".to_owned()
                } else if v.items.len() >= MAX_SET {
                    "Nine items set".to_owned()
                } else {
                    format!("+ Add {}", name_of(&v.held))
                };
                let label = fit(&*d, &label, r[2] - 8.0);
                centred(d, &label, r, if live { WHITE } else { 0xFFC0_C0C0 }, true);
            }
            Hit::Net(k) => {
                if !v.linked {
                    continue;
                }
                d.fill(r, 0xFF37_3737);
                d.fill([r[0] + 1.0, r[1] + 1.0, r[2] - 1.0, r[3] - 1.0], LIGHT);
                d.fill([r[0] + 1.0, r[1] + 1.0, r[2] - 2.0, r[3] - 2.0], SLOT);
                if let Some((id, n)) = v.network.get(page * PER_PAGE + usize::from(k)) {
                    item_counted(host, d, id, *n, r[0] + 1.0, r[1] + 1.0);
                    if hot {
                        d.fill([r[0] + 1.0, r[1] + 1.0, 16.0, 16.0], 0x80FF_FFFF);
                        tip = Some(format!("{} · {n} · click: a stack, right-click: one", name_of(id)));
                    }
                }
            }
            Hit::Up | Hit::Down => {
                if !v.linked {
                    continue;
                }
                let live = if hit == Hit::Up { page > 0 } else { page + 1 < pages(v.network.len()) };
                button(d, r, if live && hot { BUTTON_HOT } else { BUTTON });
                centred(d, if hit == Hit::Up { "^" } else { "v" }, r, if live { WHITE } else { 0xFFC0_C0C0 }, true);
            }
        }
    }
    if v.linked {
        let label = format!("Send from the network ({}/{})", page + 1, pages(v.network.len()));
        d.text(&label, [o[0] + PAD, o[1] + NET_Y - 11.0], TEXT, false);
        if v.network.is_empty() {
            centred(d, "The racks are empty", [o[0], o[1] + NET_Y + 23.0, W, 8.0], TEXT, false);
        }
    } else {
        d.text("Send from the network", [o[0] + PAD, o[1] + NET_Y - 11.0], TEXT, false);
        centred(d, "Not on a controller's universal pipes", [o[0], o[1] + NET_Y + 23.0, W, 8.0], 0xFF70_7070, false);
    }
    let line = MODE_LINES.get(usize::from(v.mode)).copied().unwrap_or("");
    centred(d, line, [o[0], o[1] + MODE_Y + 46.0, W, 8.0], TEXT, false);
    d.text("Takes", [o[0] + PAD, o[1] + TAKES_Y - 11.0], TEXT, false);
    d.text("Set items", [o[0] + PAD, o[1] + SET_Y - 11.0], TEXT, false);
    if let Some(tip) = tip {
        let tw = d.text_width(&tip);
        let x = (mouse[0] + 8.0).min(rect[0] + rect[2] - tw - 6.0);
        d.fill([x - 3.0, mouse[1] - 15.0, tw + 6.0, 12.0], 0xF010_0010);
        d.text(&tip, [x, mouse[1] - 13.0], WHITE, false);
    }
}

/// The mouse wheel over the menu pages through the network's items.
pub fn scrolled(by: f64) {
    let n = VIEW.lock().ok().and_then(|v| v.as_ref().map(|v| v.network.len())).unwrap_or(0);
    let page = PAGE.load(Ordering::Relaxed).min(pages(n) - 1);
    let next = if by > 0.0 { page.saturating_sub(1) } else { (page + 1).min(pages(n) - 1) };
    PAGE.store(next, Ordering::Relaxed);
}

pub fn pressed(rect: [f32; 4], mouse: [f32; 2], button: i32) {
    if button != 0 && button != 1 {
        return;
    }
    let Some(mut v) = VIEW.lock().ok().and_then(|v| v.clone()) else { return };
    let Some((_, hit)) = areas(origin(rect)).into_iter().find(|(r, _)| inside(*r, mouse)) else { return };
    if let Hit::Net(k) = hit {
        let page = PAGE.load(Ordering::Relaxed).min(pages(v.network.len()) - 1);
        if v.linked
            && let Some((id, _)) = v.network.get(page * PER_PAGE + usize::from(k))
        {
            act(Act::Send(id.clone(), button == 1));
        }
        return;
    }
    if button != 0 {
        return;
    }
    match hit {
        Hit::Net(_) => {}
        Hit::Up | Hit::Down => {
            if v.linked {
                scrolled(if hit == Hit::Up { 1.0 } else { -1.0 });
            }
        }
        Hit::Mode(m) => {
            v.mode = m;
            act(Act::Mode(m));
        }
        Hit::Toggle(bit) => {
            v.takes ^= bit;
            act(Act::Toggle(bit));
        }
        Hit::Slot(s) => {
            if usize::from(s) < v.items.len() {
                v.items.remove(usize::from(s));
                act(Act::Remove(s));
            }
        }
        Hit::AddHeld => {
            if !v.held.is_empty() && v.items.len() < MAX_SET && !v.items.contains(&v.held) {
                v.items.push(v.held.clone());
                act(Act::AddHeld);
            }
        }
    }
    if let Ok(mut view) = VIEW.lock() {
        *view = Some(v);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn views_and_acts_are_kept_as_sent() {
        let v = View {
            title: "Kappa Boiler".into(),
            face: 3,
            mode: 2,
            takes: 9,
            items: vec!["minecraft:coal".into(), "minecraft:iron_ore".into()],
            held: "minecraft:diamond".into(),
            linked: true,
            network: vec![("minecraft:cobblestone".into(), 9_000_000_000), ("minecraft:dirt".into(), 3)],
        };
        assert_eq!(decode_view(&encode_view(&v)), Some(v));
        assert_eq!(decode_view(&encode_view(&View::default())), Some(View::default()));
        for a in [Act::Mode(3), Act::Toggle(8), Act::AddHeld, Act::Remove(4), Act::Closed, Act::Send("minecraft:dirt".into(), true)] {
            assert_eq!(decode_act(&encode_act(&a)), Some(a));
        }
        assert_eq!(decode_act(&[9]), None);
    }

    #[test]
    fn every_button_fits_on_the_panel() {
        for (r, _) in areas([0.0, 0.0]) {
            assert!(r[0] >= PAD && r[1] >= 0.0 && r[0] + r[2] <= W - PAD + 0.01 && r[1] + r[3] <= H - 4.0, "{r:?}");
        }
    }
}
