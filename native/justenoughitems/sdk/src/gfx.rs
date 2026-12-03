// Just Enough Items for Horizon: the drawing primitives the overlays, the recipes
// screen and the config screen are made of, on the game's `DrawContext`: fills,
// JEI's sprites (whole, in parts, nine-sliced), text, JEI's buttons, items and
// tooltips. One `Gfx` lives for one hook call.
use crate::runtime::{Rect, inside};
use crate::sprites::{self, Sprite};
use mod_api::text::TextStyle;
use mod_api::{ClientHost, DrawContext, ItemStack, Text};

pub struct Gfx<'a> {
    pub draw: &'a mut dyn DrawContext,
    pub host: &'a dyn ClientHost,
    /// The pointer in GUI pixels.
    pub cursor: (f32, f32),
    /// The GUI's size.
    pub width: f32,
    pub height: f32,
}

impl<'a> Gfx<'a> {
    pub fn new(draw: &'a mut dyn DrawContext, host: &'a dyn ClientHost, mouse: [f32; 2]) -> Gfx<'a> {
        let [width, height] = draw.size();
        Gfx { draw, host, cursor: (mouse[0], mouse[1]), width, height }
    }
}

pub fn fill(g: &mut Gfx<'_>, r: Rect, color: u32) {
    if r[2] > 0.0 && r[3] > 0.0 {
        g.draw.fill(r, color);
    }
}

/// Part `src` (`[x, y, w, h]` in the sprite's pixels) of a sprite into `dst`.
fn part(g: &mut Gfx<'_>, s: &Sprite, src: Rect, dst: Rect) {
    if src[2] > 0.0 && src[3] > 0.0 && dst[2] > 0.0 && dst[3] > 0.0 {
        g.draw.sprite(s.name, src, dst, None);
    }
}

/// One of JEI's sprites at its size, `scale` times.
pub fn blit(g: &mut Gfx<'_>, s: &Sprite, x: f32, y: f32, scale: f32) {
    let (w, h) = (f32::from(s.width), f32::from(s.height));
    part(g, s, [0.0, 0.0, w, h], [x, y, w * scale, h * scale]);
}

/// A sprite drawn into `dst`, stretched.
pub fn blit_to(g: &mut Gfx<'_>, s: &Sprite, dst: Rect) {
    part(g, s, [0.0, 0.0, f32::from(s.width), f32::from(s.height)], dst);
}

/// Columns `cols` and rows `rows` of a sprite, at `at`, at its size.
pub fn blit_part(g: &mut Gfx<'_>, s: &Sprite, at: (f32, f32), cols: (u16, u16), rows: (u16, u16)) {
    let (x0, y0) = (f32::from(cols.0), f32::from(rows.0));
    let (w, h) = (f32::from(cols.1.saturating_sub(cols.0)), f32::from(rows.1.saturating_sub(rows.0)));
    part(g, s, [x0, y0, w, h], [at.0, at.1, w, h]);
}

/// A nine-slice sprite over `r`: its corners as they are, its edges and middle
/// stretched (plain colours in JEI's backgrounds).
pub fn nine(g: &mut Gfx<'_>, s: &Sprite, r: Rect) {
    let Some([l, t, rt, b]) = s.border else {
        blit(g, s, r[0], r[1], 1.0);
        return;
    };
    let (w, h) = (f32::from(s.width), f32::from(s.height));
    let (l, t, rt, b) = (f32::from(l), f32::from(t), f32::from(rt), f32::from(b));
    let rw = r[2].max(l + rt);
    let rh = r[3].max(t + b);
    let (x, y) = (r[0], r[1]);
    let (mw, mh) = (rw - l - rt, rh - t - b);
    let (sw, sh) = (w - l - rt, h - t - b);
    // Corners.
    part(g, s, [0.0, 0.0, l, t], [x, y, l, t]);
    part(g, s, [w - rt, 0.0, rt, t], [x + rw - rt, y, rt, t]);
    part(g, s, [0.0, h - b, l, b], [x, y + rh - b, l, b]);
    part(g, s, [w - rt, h - b, rt, b], [x + rw - rt, y + rh - b, rt, b]);
    // Edges and middle.
    part(g, s, [l, 0.0, sw, t], [x + l, y, mw, t]);
    part(g, s, [l, h - b, sw, b], [x + l, y + rh - b, mw, b]);
    part(g, s, [0.0, t, l, sh], [x, y + t, l, mh]);
    part(g, s, [w - rt, t, rt, sh], [x + rw - rt, y + t, rt, mh]);
    part(g, s, [l, t, sw, sh], [x + l, y + t, mw, mh]);
}

pub fn text(g: &mut Gfx<'_>, s: &str, x: f32, y: f32, color: u32, shadow: bool) {
    g.draw.text(s, [x.floor(), y.floor()], color, shadow);
}

pub fn width(g: &Gfx<'_>, s: &str) -> f32 {
    g.draw.text_width(s)
}

/// `s` cut with "..." to fit `max` pixels.
pub fn fit(g: &Gfx<'_>, s: &str, max: f32) -> String {
    if width(g, s) <= max {
        return s.to_owned();
    }
    let mut out = String::new();
    for c in s.chars() {
        if width(g, &format!("{out}{c}...")) > max {
            break;
        }
        out.push(c);
    }
    format!("{out}...")
}

/// One of JEI's buttons: pressed, active or greyed, lit under the pointer.
pub fn button(g: &mut Gfx<'_>, r: Rect, active: bool, pressed: bool) {
    let hovered = inside(g.cursor, r);
    if pressed {
        let s = if hovered { &sprites::BUTTON_PRESSED_HIGHLIGHT } else { &sprites::BUTTON_PRESSED };
        nine(g, s, r);
        return;
    }
    let s = match (active, hovered) {
        (false, _) => &sprites::BUTTON_DISABLED,
        (true, false) => &sprites::BUTTON_ENABLED,
        (true, true) => &sprites::BUTTON_HIGHLIGHT,
    };
    nine(g, s, r);
}

/// A button with JEI's page arrow.
pub fn arrow_button(g: &mut Gfx<'_>, r: Rect, back: bool, active: bool) {
    button(g, r, active, false);
    let icon = if back { &sprites::ICON_ARROW_PREVIOUS } else { &sprites::ICON_ARROW_NEXT };
    let (w, h) = (f32::from(icon.width), f32::from(icon.height));
    blit(g, icon, r[0] + ((r[2] - w) / 2.0).floor(), r[1] + ((r[3] - h) / 2.0).floor(), 1.0);
}

/// The vanilla slot highlight behind (`back`) or over an item: 4 pixels round its 16.
pub fn highlight(g: &mut Gfx<'_>, x: f32, y: f32, size: f32, back: bool) {
    let name = if back { "gui/sprites/container/slot_highlight_back" } else { "gui/sprites/container/slot_highlight_front" };
    g.draw.sprite(name, [0.0, 0.0, 24.0, 24.0], [x - 4.0, y - 4.0, size + 8.0, size + 8.0], None);
}

/// A stack with its decorations and count, as a slot draws it.
pub fn item(g: &mut Gfx<'_>, stack: &ItemStack, x: f32, y: f32) {
    g.draw.gui_draw_item_with(stack, [x, y], None);
}

pub fn intersects(a: Rect, b: Rect) -> bool {
    a[0] < b[0] + b[2] && b[0] < a[0] + a[2] && a[1] < b[1] + b[3] && b[1] < a[1] + a[3]
}

/// A line of a tooltip in one colour (0xAARRGGBB; `u32::MAX` keeps the text's own).
pub fn line(s: impl Into<String>, color: u32) -> Text {
    let text = Text::literal(s.into());
    if color == u32::MAX {
        return text;
    }
    let mut style = TextStyle::default();
    style.color = Some(format!("#{:06X}", color & 0x00ff_ffff));
    text.with_style(style)
}

/// The mod's name at the foot of an item tooltip, blue and italic, as JEI adds it.
pub fn mod_line(name: &str) -> Text {
    let mut style = TextStyle::default();
    style.color = Some("blue".to_owned());
    style.italic = Some(true);
    Text::literal(name.to_owned()).with_style(style)
}

/// A tooltip at the pointer.
pub fn tooltip(g: &mut Gfx<'_>, lines: &[Text]) {
    if !lines.is_empty() {
        let _ = g.draw.gui_tooltip(lines, [g.cursor.0, g.cursor.1]);
    }
}
