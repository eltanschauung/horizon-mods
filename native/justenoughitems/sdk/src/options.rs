// Just Enough Items for Horizon: where JEI's config screen (MezzConfig GUI's,
// `config`) opens, as our Mod Menu's protocol has it:
//
// - JEI's config button beside a container screen: over that screen;
// - the "JEI Config: Open..." row of Options > Mods > Just Enough Items (a choice
//   whose every change opens it, `setting_changed`): over the Options screen, which
//   stays undrawn under it;
// - Mod Menu's Configure, which opens JEI's own mod screen
//   (`mod_screen_open("justenoughitems")`): over that screen, which closes with it.
//
// While it is open it draws itself in `screen_render_post` over everything and
// takes all of the screen's input; Escape and E close it, back to the screen under it.
use crate::config;
use crate::gfx::Gfx;
use crate::runtime::ID;
use mod_api::{ClientHost, ScreenView};
use std::cell::Cell;

/// The setting of the "Open..." row on the mod's page.
pub const SETTING: &str = "config_screen";

thread_local! {
    /// The screen it is drawn over, by its id ("" until the first frame shows which),
    /// and whether that is JEI's own mod screen (Mod Menu's Configure).
    static OVER: Cell<Option<(&'static str, bool)>> = const { Cell::new(None) };
    /// Mouse buttons whose press the screen took, so their release is taken too.
    static TAKEN: Cell<u8> = const { Cell::new(0) };
    /// The config button or the page's row asked for it: opened at the next frame.
    static ASKED: Cell<Option<&'static str>> = const { Cell::new(None) };
}

/// JEI's config button (over the screen that is up) or the page's row (over Options).
pub fn ask(over: &'static str) {
    ASKED.with(|a| a.set(Some(over)));
}

pub fn is_open() -> bool {
    OVER.with(Cell::get).is_some() && config::is_open()
}

fn open(host: &dyn ClientHost, over: &'static str, own: bool) {
    config::open(host);
    OVER.with(|o| o.set(Some((over, own))));
    TAKEN.with(|t| t.set(0));
}

/// Once a frame (`render_frame_pre`): a request, Mod Menu's Configure, and the closing.
pub fn frame(host: &mut dyn ClientHost) {
    let mine = host.mod_screen() == Some(ID);
    if let Some(over) = ASKED.with(|a| a.take()) {
        open(host, over, false);
    }
    // Mod Menu opened JEI's screen: the config screen goes on it.
    if mine && OVER.with(Cell::get).is_none() {
        open(host, "mod", true);
    }
    let Some((_, own)) = OVER.with(Cell::get) else { return };
    let closed = config::with(|c| c.closed).unwrap_or(true) || (own && !mine);
    if closed {
        OVER.with(|o| o.set(None));
        config::close();
        if own && mine {
            host.mod_screen_close(ID);
        }
    }
}

fn over(screen: &ScreenView<'_>) -> bool {
    // Remember which screen it sits on: that screen going away some other way closes it too.
    match OVER.with(Cell::get) {
        Some(("", own)) => {
            OVER.with(|o| o.set(Some((screen.id, own))));
            config::is_open()
        }
        Some((id, _)) if id == screen.id => config::is_open(),
        Some(_) => {
            config::with(|c| c.closed = true);
            false
        }
        None => false,
    }
}

/// The screen under it isn't drawn while it is open over Options (`screen_render_pre`):
/// the menu's background is see-through.
pub fn hides(screen: &ScreenView<'_>) -> bool {
    screen.id == "options" && OVER.with(Cell::get).is_some_and(|(id, _)| id == "options") && config::is_open()
}

/// Draws the screen over everything (`screen_render_post`): the menu's background
/// first, then the screen, then its tooltip.
pub fn render(g: &mut Gfx<'_>, screen: &ScreenView<'_>) {
    if !over(screen) {
        return;
    }
    let in_world = g.host.local_player().is_some();
    if in_world {
        g.host.apply_screen_blur();
    }
    let (w, h) = (g.width, g.height);
    g.draw.draw_menu_background([0.0, 0.0, w, h], in_world);
    config::draw(g);
}

fn bit(button: i32) -> u8 {
    1 << button.clamp(0, 7)
}

pub fn pressed(host: &dyn ClientHost, screen: &ScreenView<'_>, button: i32, modifiers: u32) -> bool {
    if !over(screen) {
        return false;
    }
    TAKEN.with(|t| t.set(t.get() | bit(button)));
    config::press(host, (screen.mouse[0], screen.mouse[1]), button, modifiers);
    true
}

pub fn released(host: &dyn ClientHost, screen: &ScreenView<'_>, button: i32) -> bool {
    let taken = TAKEN.with(|t| {
        let was = t.get() & bit(button) != 0;
        t.set(t.get() & !bit(button));
        was
    });
    if !over(screen) {
        return taken;
    }
    config::release(host, (screen.mouse[0], screen.mouse[1]), button);
    true
}

pub fn dragged(host: &dyn ClientHost, screen: &ScreenView<'_>, button: i32) -> bool {
    if !over(screen) {
        return false;
    }
    config::drag(host, (screen.mouse[0], screen.mouse[1]), button);
    true
}

pub fn scrolled(host: &dyn ClientHost, screen: &ScreenView<'_>, scroll: [f64; 2]) -> bool {
    if !over(screen) {
        return false;
    }
    config::scroll(host, (screen.mouse[0], screen.mouse[1]), scroll[1]);
    true
}

/// A key: the screen takes every one (its own Escape too, so the screen under it stays).
pub fn key_pressed(host: &dyn ClientHost, screen: &ScreenView<'_>, key: &str, modifiers: u32) -> bool {
    if !over(screen) {
        return false;
    }
    config::key(host, key, modifiers);
    true
}

pub fn key_released(screen: &ScreenView<'_>) -> bool {
    over(screen)
}

pub fn char_typed(host: &dyn ClientHost, screen: &ScreenView<'_>, c: char) -> bool {
    if !over(screen) {
        return false;
    }
    config::char_typed(host, c);
    true
}
