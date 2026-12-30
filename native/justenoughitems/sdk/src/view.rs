// Just Enough Items for Horizon: drawing. The ingredient list right of the
// container screen, the bookmarks left of it, and the recipes screen over it,
// laid out with JEI's own numbers (`IngredientListOverlayLayout`,
// `BookmarkOverlayLayout`, `RecipesGui`, the vanilla categories) in JEI's own
// sprites. Drawn at `screen_render_foreground` (the screen's contents done,
// its tooltips and the carried stack still to come), as JEI draws its overlays
// before the screen's tooltips; JEI's own tooltip waits for `screen_render_post`.
// Every part drawn is recorded in `State::hits` for the mouse and keys.
use crate::data::Data;
use crate::glue::{self, Hit, State};
use crate::gfx::*;
use crate::runtime::{self as jei, Category, Lookup, Rect, Recipe, Stack, inside};
use crate::sprites;
use mod_api::{ItemStack, Text};
use std::time::Instant;
/// An ingredient's cell (16 and a pixel round it).
const CELL: f32 = 18.0;
/// `BORDER_MARGIN`: round every panel and row.
const MARGIN: f32 = 6.0;
/// The page row and the search row.
const ROW: f32 = 20.0;
/// The ingredient list's and the bookmarks' most columns and rows.
const MAX_COLUMNS: usize = 9;
const MAX_ROWS: usize = 16;
/// The recipes screen (`RecipesGui`): least width, least and greatest
/// height, the window's padding, the small arrow buttons, the tabs.
const MIN_WIDTH: f32 = 198.0;
const MIN_HEIGHT: f32 = 175.0;
const MAX_HEIGHT: f32 = 350.0;
const PADDING: f32 = 6.0;
const SMALL: f32 = 13.0;
const TAB: f32 = 24.0;
/// A recipe's border, the space between recipes, its "+" button.
const RECIPE_BORDER: f32 = 4.0;
const RECIPE_GAP: f32 = 4.0;
const RECIPE_BUTTON: f32 = 13.0;
const MAX_RECIPE_COLUMNS: usize = 2;

const WHITE: u32 = 0xffff_ffff;
const GREY: u32 = 0xff80_8080;
const NAV_FILL: u32 = 0x3000_0000;
const DIM: u32 = 0xe810_1010;
const RED_TEXT: u32 = 0xffff_0000;
const GREEN: u32 = 0xff80_ff20;
const GREEN_ERROR: u32 = 0xffff_6060;
const GOLD: u32 = 0xffff_aa00;
const DARK_GREY: u32 = 0xff55_5555;

// ---- where things go ----------------------------------------------------------------

/// What the overlays keep out of: the rectangles the open screen keeps clear
/// beside its window (the recipe book, the creative tab rows, the active effects,
/// what other mods report).
fn exclusions(g: &Gfx<'_>) -> Vec<Rect> {
    g.host.screen_exclusion()
}

/// The page row JEI draws over a grid (`PageNavigation`): the two buttons, the
/// dark strip between them and "page/pages".
fn page_row(g: &mut Gfx<'_>, nav: Rect, page: usize, pages: usize) -> (Rect, Rect) {
    let b = ROW.min(nav[3]).min(nav[2] / 2.0);
    let back = [nav[0], nav[1], b, b];
    let next = [nav[0] + nav[2] - b, nav[1], b, b];
    fill(g, [back[0] + b, nav[1], next[0] - back[0] - b, b], NAV_FILL);
    arrow_button(g, back, true, pages > 1);
    arrow_button(g, next, false, pages > 1);
    let label = format!("{}/{}", page + 1, pages);
    let w = width(g, &label);
    if w <= nav[2] - 40.0 {
        text(g, &label, nav[0] + ((nav[2] - w) / 2.0).round(), nav[1] + ((b - 9.0) / 2.0).round(), WHITE, true);
    }
    (back, next)
}

/// The game's text for a translation key, else `default`.
fn tr_or(g: &Gfx<'_>, key: &str, default: &str) -> String {
    g.host.translate(key).unwrap_or_else(|| default.to_owned())
}

/// A grid of cells laid out as JEI's `IngredientGridWithNavigationLayout`:
/// the free cells (those clear of `exclusions`) and the page row above.
struct Grid {
    cells: Vec<(f32, f32)>,
    rect: Rect,
    nav: Rect,
}

fn grid(avail: Rect, right: bool, items: Option<usize>, exclusions: &[Rect]) -> Option<Grid> {
    // insetBy(6), the page row reserved above.
    let a = [avail[0] + MARGIN, avail[1] + MARGIN + ROW + 2.0, avail[2] - 2.0 * MARGIN, avail[3] - 2.0 * MARGIN - ROW - 2.0];
    let columns = ((a[2] / CELL).floor().max(0.0) as usize).min(MAX_COLUMNS);
    let mut rows = ((a[3] / CELL).floor().max(0.0) as usize).min(MAX_ROWS);
    if columns < 2 || rows < 1 {
        return None;
    }
    // shrinkToFit: as few rows as hold every item.
    if let Some(n) = items
        && n <= columns * rows
    {
        rows = n.max(1).div_ceil(columns);
    }
    let w = columns as f32 * CELL;
    let x = if right { a[0] + a[2] - w } else { a[0] };
    let rect = [x, a[1], w, rows as f32 * CELL];
    let mut cells = Vec::new();
    for r in 0..rows {
        for c in 0..columns {
            let cx = x + c as f32 * CELL;
            let cy = a[1] + r as f32 * CELL;
            let grown = [cx - 2.0, cy - 2.0, CELL + 4.0, CELL + 4.0];
            if !exclusions.iter().any(|e| intersects(grown, *e)) {
                cells.push((cx, cy));
            }
        }
    }
    if cells.is_empty() {
        return None;
    }
    let nav = [x, a[1] - ROW - 2.0, w, ROW];
    // A page row under something (the toasts): the grid goes below it.
    if let Some(bottom) = exclusions
        .iter()
        .filter(|e| intersects(nav, **e))
        .map(|e| e[1] + e[3])
        .reduce(f32::max)
        && bottom > avail[1]
    {
        let moved = [avail[0], bottom, avail[2], avail[3] - (bottom - avail[1])];
        return grid(moved, right, items, exclusions);
    }
    Some(Grid { cells, rect, nav })
}

/// What JEI shows over everything at the end of the frame.
pub struct Tip {
    pub stack: Option<ItemStack>,
    /// Lines under the stack's name, or the whole tooltip without a stack.
    pub lines: Vec<(String, u32)>,
}

impl Tip {
    fn text(lines: Vec<(String, u32)>) -> Tip {
        Tip { stack: None, lines }
    }
    fn stack(stack: ItemStack) -> Tip {
        Tip { stack: Some(stack), lines: Vec::new() }
    }
}

// ---- the whole frame --------------------------------------------------------------------

/// Draws the overlays (and the recipes screen when it is up) over the open
/// container screen; keeps JEI's tooltip for `tooltip`.
pub fn draw(g: &mut Gfx<'_>, s: &mut State) {
    s.tip = None;
    let tip = frame(g, s);
    if !s.carrying {
        s.tip = tip;
    }
}

/// JEI's tooltip, over the screen and its own tooltips (`screen_render_post`):
/// a stack's whole tooltip with JEI's lines and the mod's name, or text.
pub fn tooltip(g: &mut Gfx<'_>, s: &State) {
    let Some(tip) = &s.tip else { return };
    let mut lines: Vec<Text> = Vec::new();
    if let Some(stack) = &tip.stack {
        lines = glue::stack_tooltip(g.host, stack, s.advanced);
        lines.extend(tip.lines.iter().map(|(l, c)| line(l.clone(), *c)));
        if s.settings.is_some_and(|x| x.mod_name) {
            lines.push(mod_line(&glue::mod_name(&glue::namespace(g.host, stack))));
        }
    } else {
        lines.extend(tip.lines.iter().map(|(l, c)| line(l.clone(), *c)));
    }
    tooltip_lines(g, &lines);
}

fn tooltip_lines(g: &mut Gfx<'_>, lines: &[Text]) {
    crate::gfx::tooltip(g, lines);
}

fn frame(g: &mut Gfx<'_>, s: &mut State) -> Option<Tip> {
    let settings = s.settings.unwrap_or_default();
    s.hits.clear();
    let millis = s.started.get_or_insert_with(Instant::now).elapsed().as_millis() as u64;
    s.data.as_ref()?;
    let mut tip = None;
    let container = s.screen_rect;
    let mut exclusion = exclusions(g);
    // The area the overlays keep beside: the recipes screen's when it is up.
    let mut gui = container;
    if s.recipes.is_open() {
        fill(g, [0.0, 0.0, g.width, g.height], DIM);
        exclusion.clear();
        if let Some((area, t)) = recipes_screen(g, s, millis) {
            gui = area;
            tip = t;
        }
    }
    if let Some(t) = ingredient_list(g, s, gui, &exclusion, settings) {
        tip = Some(t);
    }
    if let Some(t) = bookmark_list(g, s, gui, &exclusion, settings) {
        tip = Some(t);
    }
    if let Some((note, at)) = &s.note
        && at.elapsed().as_secs() < 3
    {
        let w = width(g, note);
        let x = ((g.width - w) / 2.0).floor();
        fill(g, [x - 3.0, 3.0, w + 6.0, 12.0], 0xc000_0000);
        text(g, note, x, 5.0, 0xffff_5555, true);
    }
    tip
}

// ---- the ingredient list (`IngredientListOverlay`) --------------------------------------

fn ingredient_list(
    g: &mut Gfx<'_>,
    s: &mut State,
    gui: Rect,
    exclusions: &[Rect],
    settings: jei::Settings,
) -> Option<Tip> {
    let ru = s.ru;
    let right = gui[0] + gui[2];
    let display: Rect = [right, 0.0, (g.width - right).max(0.0), g.height];
    let centered = settings.center_search && gui[1] + gui[3] + ROW < g.height;
    let avail = if centered { display } else { [display[0], 0.0, display[2], g.height - ROW - 2.0] };
    let list = if settings.overlay { glue::filtered(g.host, s) } else { Vec::new() };
    let laid = grid(avail, true, None, exclusions);
    // The search row: under the list, or centred under the screen.
    let inset = [display[0] + MARGIN, MARGIN, display[2] - 2.0 * MARGIN, g.height - 2.0 * MARGIN];
    let row_y = inset[1] + inset[3] - ROW;
    let row: Rect = if centered {
        [gui[0], row_y, gui[2], ROW]
    } else if let Some(gr) = &laid {
        [gr.rect[0], row_y, gr.rect[2], ROW]
    } else {
        [inset[0], row_y, inset[2], ROW]
    };
    if row[2] < ROW {
        return None;
    }
    let search_rect: Rect = [row[0], row[1], row[2] - ROW, ROW];
    let config_rect: Rect = [row[0] + row[2] - ROW, row[1], ROW, ROW];
    let mut hits: Vec<(Rect, Hit)> = Vec::new();
    let mut tip = None;

    if settings.overlay {
        if s.filtered_text_changed() {
            s.list_page = 0;
        }
        let empty = list.is_empty();
        nine(g, &sprites::SEARCH_BACKGROUND, search_rect);
        let field = glue::search_box(s);
        field.rect = glue::search_field_rect(search_rect);
        field.bordered = false;
        field.text_color = if empty && !field.value().is_empty() { RED_TEXT } else { WHITE };
        let _ = s.search.draw(g.draw, g.host, [g.cursor.0, g.cursor.1]);
        hits.push((search_rect, Hit::Search));
    }

    // The config button: JEI's gear, red in cheat mode.
    button(g, config_rect, true, false);
    let icon = if settings.cheat { &sprites::ICON_CONFIG_CHEAT } else { &sprites::ICON_CONFIG };
    blit(g, icon, config_rect[0] + 2.0, config_rect[1] + 2.0, 1.0);
    hits.push((config_rect, Hit::Config));
    if inside(g.cursor, config_rect) {
        let mut lines = vec![(jei::tr(ru, "config").to_owned(), WHITE)];
        if !settings.overlay {
            lines.push((jei::tr(ru, "overlay_off").to_owned(), GOLD));
            lines.push((jei::tr(ru, "overlay_off_fix").to_owned(), 0xffaa_aaaa));
        }
        if settings.cheat {
            lines.push((jei::tr(ru, "cheat_on").to_owned(), 0xffff_5555));
        }
        lines.push((jei::tr(ru, "cheat_hint").to_owned(), 0xffaa_aaaa));
        tip = Some(Tip::text(lines));
    }

    if let (true, Some(gr)) = (settings.overlay, laid) {
        let per = gr.cells.len();
        s.list_per = per;
        let pages = jei::pages(list.len(), per);
        s.list_page = s.list_page.min(pages - 1);
        let bg: Rect = [gr.nav[0], gr.nav[1], gr.rect[2], gr.rect[1] + gr.rect[3] - gr.nav[1]];
        hits.insert(0, (bg, Hit::Area));
        let (back, next) = page_row(g, gr.nav, s.list_page, pages);
        hits.push((back, Hit::ListPage(-1)));
        hits.push((next, Hit::ListPage(1)));
        let data = s.data.as_ref()?;
        for (&(x, y), &id) in gr.cells.iter().zip(list.iter().skip(s.list_page * per)) {
            let Some(ingredient) = data.ingredient(id) else {
                continue;
            };
            let cell = [x, y, CELL, CELL];
            let hovered = inside(g.cursor, cell);
            if hovered {
                highlight(g, x + 1.0, y + 1.0, 16.0, true);
            }
            item(g, &ingredient.stack, x + 1.0, y + 1.0);
            if hovered {
                highlight(g, x + 1.0, y + 1.0, 16.0, false);
                tip = Some(Tip::stack(ingredient.stack.clone()));
            }
            hits.push((cell, Hit::List(id)));
        }
    }
    s.hits.extend(hits);
    tip
}

// ---- the bookmarks (`BookmarkOverlay`) ------------------------------------------------

fn bookmark_list(
    g: &mut Gfx<'_>,
    s: &mut State,
    gui: Rect,
    exclusions: &[Rect],
    settings: jei::Settings,
) -> Option<Tip> {
    let ru = s.ru;
    let mut right = gui[0].max(0.0);
    for e in exclusions {
        if e[1] < gui[1] + gui[3] && e[1] + e[3] > gui[1] && e[0] > 0.0 && e[0] < gui[0] && e[0] + e[2] >= gui[0] {
            right = right.min(e[0]);
        }
    }
    let display: Rect = [0.0, 0.0, right, g.height];
    let avail: Rect = [0.0, 0.0, right, g.height - ROW - 2.0];
    let keys = glue::bookmarks(s).keys.clone();
    let data = s.data.as_ref()?;
    let ids: Vec<u32> = keys.iter().filter_map(|k| data.ingredient_by_key(k)).collect();
    let laid = grid(avail, false, Some(ids.len()), &[]);
    let inset = [MARGIN, MARGIN, display[2] - 2.0 * MARGIN, display[3] - 2.0 * MARGIN];
    let mut hits: Vec<(Rect, Hit)> = Vec::new();
    let mut tip = None;
    let shown = settings.overlay && settings.bookmarks && !ids.is_empty();

    // The bookmark button, bottom left: pressed while the bookmarks show.
    if inset[2] >= 42.0 && inset[3] >= ROW {
        let x = match &laid {
            Some(gr) if gr.rect[2] >= 42.0 => gr.rect[0],
            _ => inset[0],
        };
        let r: Rect = [x, inset[1] + inset[3] - ROW, ROW, ROW];
        let on = settings.bookmarks && !ids.is_empty();
        button(g, r, true, on);
        let icon = if on { &sprites::ICON_BOOKMARK_ON } else { &sprites::ICON_BOOKMARK_OFF };
        let nudge = if on { 0.5 } else { 0.0 };
        blit(g, icon, r[0] + 2.0 + nudge, r[1] + 2.0 + nudge, 1.0);
        hits.push((r, Hit::BookmarkButton));
        if inside(g.cursor, r) {
            let first = if on { "bookmarks_disable" } else { "bookmarks_enable" };
            tip = Some(Tip::text(vec![
                (jei::tr(ru, first).to_owned(), WHITE),
                (jei::tr(ru, "bookmarks_usage").to_owned(), 0xffaa_aaaa),
            ]));
        }
    }

    if let (true, Some(gr)) = (shown, laid) {
        let per = gr.cells.len();
        s.bookmark_per = per;
        let pages = jei::pages(ids.len(), per);
        s.bookmark_page = s.bookmark_page.min(pages - 1);
        let bg: Rect = [gr.nav[0], gr.nav[1], gr.rect[2], gr.rect[1] + gr.rect[3] - gr.nav[1]];
        hits.insert(0, (bg, Hit::Area));
        let (back, next) = page_row(g, gr.nav, s.bookmark_page, pages);
        hits.push((back, Hit::BookmarkPage(-1)));
        hits.push((next, Hit::BookmarkPage(1)));
        for (&(x, y), &id) in gr.cells.iter().zip(ids.iter().skip(s.bookmark_page * per)) {
            let Some(ingredient) = data.ingredient(id) else {
                continue;
            };
            let cell = [x, y, CELL, CELL];
            let hovered = inside(g.cursor, cell);
            if hovered {
                highlight(g, x + 1.0, y + 1.0, 16.0, true);
            }
            item(g, &ingredient.stack, x + 1.0, y + 1.0);
            if hovered {
                highlight(g, x + 1.0, y + 1.0, 16.0, false);
                tip = Some(Tip::stack(ingredient.stack.clone()));
            }
            hits.push((cell, Hit::Bookmark(id)));
        }
    }
    s.hits.extend(hits);
    tip
}

// ---- the recipes screen (`RecipesGui`) ----------------------------------------------

/// A category's size (`getWidth`, `getHeight`).
fn category_size(g: &Gfx<'_>, data: &Data, ru: bool, c: Category) -> (f32, f32) {
    match c {
        Category::Crafting | Category::Smelting => (116.0, 54.0),
        Category::Smoking | Category::Blasting => (82.0, 54.0),
        Category::Campfire => (82.0, 44.0),
        Category::Stonecutting => (82.0, 34.0),
        Category::SmeltingFuel | Category::SmokingFuel | Category::BlastingFuel => {
            let widest = if ru { "Плавит 10 000 000 предметов" } else { "Smelts 10,000,000 items" };
            ((18.0 + 20.0 + width(g, widest)).ceil(), 34.0)
        }
        Category::Brewing => (114.0, 61.0),
        Category::Anvil => (125.0, 38.0),
        Category::Grindstone => (73.0, 52.0),
        Category::Smithing => (108.0, 28.0),
        Category::Compostable => (120.0, 18.0),
        Category::Native(_) => data.native(c).map_or((120.0, 18.0), |n| (n.width, n.height)),
    }
}

/// A category's title: JEI's, or the game's own block name.
fn title(g: &Gfx<'_>, data: &Data, ru: bool, c: Category) -> String {
    match c {
        Category::Anvil => tr_or(g, "block.minecraft.anvil", jei::category_title(ru, c)),
        Category::Smithing => tr_or(g, "block.minecraft.smithing_table", jei::category_title(ru, c)),
        Category::Native(_) => data.native(c).map(|n| n.title.clone()).unwrap_or_default(),
        _ => jei::category_title(ru, c).to_owned(),
    }
}

/// Draws the recipes screen; returns the area the overlays keep beside (the
/// window and the catalyst tab left of it) and the tooltip.
fn recipes_screen(g: &mut Gfx<'_>, s: &mut State, millis: u64) -> Option<(Rect, Option<Tip>)> {
    let category = s.recipes.category()?;
    let ru = s.ru;
    let mod_name = s.settings.is_some_and(|x| x.mod_name);
    let badges = s.settings.is_none_or(|x| x.badges);
    let data = s.data.as_ref()?;
    let recipes: Vec<usize> = s.recipes.recipes().to_vec();
    let (cat_w, cat_h) = category_size(g, data, ru, category);
    let (craft, by_id) = (s.craft, s.by_id);
    let transfer = category == Category::Crafting && craft.is_some();
    let total_w = cat_w + if transfer { 2.0 * RECIPE_BORDER + 2.0 + RECIPE_BUTTON } else { 2.0 * RECIPE_BORDER };
    let border_w = cat_w + 2.0 * RECIPE_BORDER;
    let border_h = cat_h + 2.0 * RECIPE_BORDER;

    // The window (`RecipeGuiSizing`), stretched for wide recipes.
    let catalysts: Vec<u32> = data.index.catalysts(category).to_vec();
    let room = g.height - 58.0;
    let tall = room.max(MIN_HEIGHT);
    let h = tall.min(MAX_HEIGHT);
    let extra = tall - h;
    let x_size = MIN_WIDTH;
    let gui_left = ((g.width - x_size) / 2.0).floor();
    let gui_top = 45.0 + (extra / 2.0).floor();
    let area_w = (total_w.max(x_size - 12.0) + 12.0).floor();
    let area: Rect = [((g.width - area_w) / 2.0).floor(), gui_top, area_w, h];
    let cursor = g.cursor;
    let mut hits: Vec<(Rect, Hit)> = vec![(area, Hit::Area)];
    let mut tip: Option<Tip> = None;

    nine(g, &sprites::GUI_BACKGROUND, area);

    // The category row and the page row.
    let cat_y = gui_top + 4.0;
    let page_y = cat_y + SMALL + 2.0;
    let left_x = gui_left + PADDING;
    let right_x = gui_left + x_size - PADDING - SMALL;
    let tabs: Vec<Category> = s.recipes.tabs.iter().map(|(c, _)| *c).collect();
    fill(g, [left_x + SMALL, cat_y, right_x - left_x - SMALL, SMALL], NAV_FILL);
    arrow_button(g, [left_x, cat_y, SMALL, SMALL], true, tabs.len() > 1);
    arrow_button(g, [right_x, cat_y, SMALL, SMALL], false, tabs.len() > 1);
    hits.push(([left_x, cat_y, SMALL, SMALL], Hit::CategoryTurn(-1)));
    hits.push(([right_x, cat_y, SMALL, SMALL], Hit::CategoryTurn(1)));
    let title_area = [gui_left + 33.0, cat_y, x_size - 66.0, SMALL];
    let full = title(g, data, ru, category);
    let shown_title = fit(g, &full, title_area[2]);
    let tw = width(g, &shown_title);
    let title_rect = [title_area[0] + ((title_area[2] - tw) / 2.0).round(), cat_y + 2.0, tw, 9.0];
    text(g, &shown_title, title_rect[0], title_rect[1], WHITE, true);
    hits.push((title_rect, Hit::Title));
    if inside(cursor, title_rect) {
        let mut lines = Vec::new();
        if shown_title != full {
            lines.push((full.clone(), WHITE));
        }
        if let Some(sub) = data.native(category).map(|n| n.subtitle.clone()).filter(|t| !t.is_empty()) {
            lines.push((sub, 0xffaa_aaaa));
        }
        if !matches!(s.recipes.lookup, Some(Lookup::Category(_))) {
            lines.push((jei::tr(ru, "show_all_hotkey").to_owned(), 0xffaa_aaaa));
        }
        if !lines.is_empty() {
            tip = Some(Tip::text(lines));
        }
    }

    // The recipes' grid (`RecipeGuiGrid`).
    let layouts: Rect = [area[0] + PADDING, area[1] + 34.0, area[2] - 2.0 * PADDING, area[3] - 40.0];
    let ideal_w = x_size - 2.0 * PADDING;
    let rows = (((layouts[3] + RECIPE_GAP) / (border_h + RECIPE_GAP)).floor() as usize).max(1);
    let cols = (((ideal_w + RECIPE_GAP) / (total_w + RECIPE_GAP)).floor() as usize).clamp(1, MAX_RECIPE_COLUMNS);
    let per_page = rows * cols;
    s.per_page = per_page;
    let pages = if recipes.len() <= 1 { 1 } else { recipes.len().div_ceil(per_page) };
    s.recipes.page = s.recipes.page.min(pages - 1);
    fill(g, [left_x + SMALL, page_y, right_x - left_x - SMALL, SMALL], NAV_FILL);
    arrow_button(g, [left_x, page_y, SMALL, SMALL], true, recipes.len() > per_page);
    arrow_button(g, [right_x, page_y, SMALL, SMALL], false, recipes.len() > per_page);
    hits.push(([left_x, page_y, SMALL, SMALL], Hit::RecipePage(-1)));
    hits.push(([right_x, page_y, SMALL, SMALL], Hit::RecipePage(1)));
    let label = format!("{}/{}", s.recipes.page + 1, pages);
    let lw = width(g, &label);
    text(g, &label, left_x + ((x_size - 2.0 * PADDING - lw) / 2.0).round(), page_y + 2.0, WHITE, true);

    let col_w = ((layouts[2] - (cols - 1) as f32 * RECIPE_GAP) / cols as f32).floor();
    let spacing = (((layouts[3].max(border_h)) - rows as f32 * border_h) / (rows + 1) as f32).floor();
    let focus = s.recipes.lookup.and_then(Lookup::focus);
    let ctx = Context { data, ru, millis, focus, cursor, badges, creative: s.creative, advanced: s.advanced, shift: s.shift };
    for (i, &ri) in recipes.iter().skip(s.recipes.page * per_page).take(per_page).enumerate() {
        let Some(recipe) = data.index.recipes.get(ri) else {
            continue;
        };
        let col_x = layouts[0] + (i % cols) as f32 * (col_w + RECIPE_GAP);
        let buttons = total_w - border_w;
        let rx = if col_w > border_w + 2.0 * buttons {
            col_x + ((col_w - border_w) / 2.0).floor()
        } else {
            col_x + ((col_w - total_w) / 2.0).floor()
        };
        let ry = layouts[1] + spacing + (i / cols) as f32 * (border_h + spacing);
        nine(g, &sprites::RECIPE_BACKGROUND, [rx, ry, border_w, border_h]);
        let (ox, oy) = (rx + RECIPE_BORDER, ry + RECIPE_BORDER);
        let (slot_hits, slot_tip) = draw_recipe(&ctx, g, category, recipe, ox, oy, cat_w, cat_h);
        hits.extend(slot_hits);
        if slot_tip.is_some() {
            tip = slot_tip;
        }
        if transfer {
            let br = [ox + cat_w + RECIPE_BORDER + 2.0, oy + cat_h + RECIPE_BORDER - RECIPE_BUTTON, RECIPE_BUTTON, RECIPE_BUTTON];
            let fits = glue::can_transfer(craft, recipe) && !(by_id && recipe.id.is_empty());
            button(g, br, fits, false);
            blit(g, &sprites::ICON_TRANSFER, br[0] + 3.0, br[1] + 3.0, 1.0);
            hits.push((br, if fits { Hit::Transfer(ri) } else { Hit::Area }));
            if inside(cursor, br) {
                let mut lines = vec![(jei::tr(ru, "transfer").to_owned(), WHITE)];
                if !fits {
                    lines.push((jei::tr(ru, "too_large").to_owned(), 0xffff_5555));
                }
                tip = Some(Tip::text(lines));
            }
        }
    }

    // The catalysts (`CraftingStations`), left of the window.
    let mut left_extra = 0.0;
    if !catalysts.is_empty() {
        let avail_h = area[3] - 44.0 - 8.0;
        let mut per_col = (((avail_h - 12.0) / 16.0).floor() as usize).max(1);
        let cols = catalysts.len().div_ceil(per_col);
        per_col = catalysts.len().div_ceil(cols);
        let w = 12.0 + 16.0 * cols as f32;
        let h = 12.0 + 16.0 * per_col as f32;
        let left = area[0] - w + 6.0;
        let top = area[1];
        let tab = [left, top, w, h];
        left_extra = w - 6.0;
        nine(g, &sprites::CATALYST_TAB, tab);
        nine(g, &sprites::CATALYST_SLOT, [left + 5.0, top + 5.0, w - 10.0, h - 10.0]);
        hits.push((tab, Hit::Area));
        for (i, &id) in catalysts.iter().enumerate() {
            let (col, row) = (i / per_col, i % per_col);
            let x = left + 5.0 + 16.0 * col as f32 + 1.0;
            let y = top + 5.0 + 16.0 * row as f32 + 1.0;
            let Some(ingredient) = data.ingredient(id) else {
                continue;
            };
            let cell = [x, y, 16.0, 16.0];
            let hovered = inside(cursor, cell);
            if hovered {
                highlight(g, x, y, 16.0, true);
            }
            item(g, &ingredient.stack, x, y);
            if hovered {
                highlight(g, x, y, 16.0, false);
                tip = Some(Tip::stack(ingredient.stack.clone()));
            }
            hits.push((cell, Hit::Catalyst(id)));
        }
    }

    // The category tabs (`RecipeGuiTabs`), over the window's top edge.
    let per_tab_page = (((x_size - 4.0) / TAB).floor() as usize).clamp(1, tabs.len().max(1));
    let tab_page = s.recipes.tab / per_tab_page;
    let tab_pages = tabs.len().div_ceil(per_tab_page);
    for (n, &c) in tabs.iter().enumerate().skip(tab_page * per_tab_page).take(per_tab_page) {
        let tx = gui_left + 2.0 + (n - tab_page * per_tab_page) as f32 * TAB;
        let ty = gui_top - 21.0;
        let sprite = if n == s.recipes.tab { &sprites::TAB_SELECTED } else { &sprites::TAB_UNSELECTED };
        blit(g, sprite, tx, ty, 1.0);
        let icon = data.index.catalysts(c).first().copied().or_else(|| data.native(c).and_then(|n| n.icon));
        if let Some(i) = icon.and_then(|id| data.ingredient(id)) {
            item(g, &i.stack, tx + 4.0, ty + 4.0);
            // Fuel tabs: the station with a small flame (`IconWithFlameOverlay`).
            if matches!(c, Category::SmeltingFuel | Category::SmokingFuel | Category::BlastingFuel) {
                blit(g, &sprites::ICON_FLAME, tx + 12.0, ty + 12.0, 0.5);
            }
        }
        let r = [tx, ty, TAB, TAB];
        if inside(cursor, r) {
            let mut lines = vec![(title(g, data, ru, c), WHITE)];
            let native = data.native(c);
            if let Some(sub) = native.as_ref().map(|n| n.subtitle.clone()).filter(|t| !t.is_empty()) {
                lines.push((sub, 0xffaa_aaaa));
            }
            if mod_name {
                let name = native.map_or_else(|| "Minecraft".to_owned(), glue::native_mod_name);
                lines.push((name, 0xff55_55ff));
            }
            tip = Some(Tip::text(lines));
        }
        hits.push((r, Hit::Tab(n)));
    }
    if tab_pages > 1 {
        let nav = [gui_left + 2.0, gui_top - 43.0, x_size - 4.0, ROW];
        let (back, next) = page_row(g, nav, tab_page, tab_pages);
        hits.push((back, Hit::TabPage(-1)));
        hits.push((next, Hit::TabPage(1)));
        s.tab_scroll = per_tab_page;
    }

    s.hits.extend(hits);
    let gui = [area[0] - left_extra, area[1], area[2] + left_extra, area[3]];
    Some((gui, tip))
}

struct Context<'a> {
    data: &'a Data,
    ru: bool,
    millis: u64,
    focus: Option<u32>,
    cursor: (f32, f32),
    badges: bool,
    creative: bool,
    advanced: bool,
    shift: bool,
}

impl Context<'_> {
    /// What a slot shows now: the focus when it holds it, else one of its
    /// stacks a second (`CycleTicker`).
    fn shown(&self, stacks: &[Stack], offset: usize) -> Option<Stack> {
        if let Some(f) = self.focus
            && let Some(s) = stacks.iter().find(|s| s.id == f)
        {
            return Some(*s);
        }
        stacks.get(jei::cycle(stacks.len(), self.millis, offset)).copied()
    }
    /// Its candidates are different items that share an item tag (JEI's tag
    /// badge; one item's variants get the list badge).
    fn tagged(&self, stacks: &[Stack]) -> bool {
        let first = stacks.first().and_then(|s| self.data.ingredient(s.id)).map(|i| i.stack.item());
        if stacks.iter().all(|s| self.data.ingredient(s.id).map(|i| i.stack.item()) == first) {
            return false;
        }
        let mut tags: Option<Vec<&String>> = None;
        for s in stacks {
            let Some(i) = self.data.ingredient(s.id) else {
                return false;
            };
            let mine: Vec<&String> = i.tags().iter().collect();
            tags = Some(match tags {
                None => mine,
                Some(t) => t.into_iter().filter(|x| mine.contains(x)).collect(),
            });
        }
        tags.is_some_and(|t| !t.is_empty())
    }
}

/// How a slot looks.
#[derive(Clone, Copy, PartialEq)]
enum Frame {
    /// No background (drawn by the category's own picture).
    None,
    /// `slot`, 18x18, hover 18x18.
    Standard,
    /// `output_slot`, 26x26, hover 16x16.
    Output,
}

struct Slot<'a> {
    stacks: &'a [Stack],
    x: f32,
    y: f32,
    frame: Frame,
    offset: usize,
    /// Lines under the item's name in its tooltip.
    lines: Vec<(String, u32)>,
}

fn slot(ctx: &Context<'_>, g: &mut Gfx<'_>, hits: &mut Vec<(Rect, Hit)>, slot: Slot<'_>) -> Option<Tip> {
    match slot.frame {
        Frame::Standard => blit(g, &sprites::SLOT, slot.x - 1.0, slot.y - 1.0, 1.0),
        Frame::Output => blit(g, &sprites::OUTPUT_SLOT, slot.x - 5.0, slot.y - 5.0, 1.0),
        Frame::None => {}
    }
    let shown = ctx.shown(slot.stacks, slot.offset)?;
    let stack = ctx.data.stack(shown)?;
    let hover = if slot.frame == Frame::Standard {
        [slot.x - 1.0, slot.y - 1.0, CELL, CELL]
    } else {
        [slot.x, slot.y, 16.0, 16.0]
    };
    let hovered = inside(ctx.cursor, hover);
    if hovered {
        highlight(g, slot.x, slot.y, 16.0, true);
    }
    item(g, &stack, slot.x, slot.y);
    if ctx.badges && slot.stacks.len() > 1 {
        let badge = if ctx.tagged(slot.stacks) { &sprites::ICON_TAG } else { &sprites::ICON_LIST };
        blit(g, badge, slot.x + 8.0, slot.y - 1.0, 1.0);
    }
    hits.push((hover, Hit::Slot(shown.id)));
    if hovered {
        highlight(g, slot.x, slot.y, 16.0, false);
        return Some(Tip { stack: Some(stack), lines: slot.lines });
    }
    None
}

/// The recipe ID line JEI adds to an output's tooltip with Shift or F3+H.
fn recipe_id_lines(ctx: &Context<'_>, r: &Recipe) -> Vec<(String, u32)> {
    let advanced = ctx.advanced;
    if r.id.is_empty() || !(advanced || ctx.shift) {
        return Vec::new();
    }
    vec![(format!("{}{}", jei::tr(ctx.ru, "recipe_id"), r.id), DARK_GREY)]
}

/// The animated arrow, filled over `ticks` (`addAnimatedRecipeArrowWidget`).
fn arrow(g: &mut Gfx<'_>, x: f32, y: f32, ticks: u32, millis: u64) {
    blit(g, &sprites::RECIPE_ARROW, x, y, 1.0);
    let cycle = u64::from(ticks.max(1)) * 50;
    let w = ((millis % cycle) * 23 / cycle).min(22) as u16;
    if w > 0 {
        blit_part(g, &sprites::RECIPE_ARROW_FILLED, (x, y), (0, w), (0, 16));
    }
}

/// The flame, burning down over `ticks` (`addAnimatedRecipeFlameWidget`).
fn flame(g: &mut Gfx<'_>, x: f32, y: f32, ticks: u32, millis: u64) {
    blit(g, &sprites::ICON_FLAME_EMPTY, x, y, 1.0);
    let cycle = u64::from(ticks.max(1)) * 50;
    let top = ((millis % cycle) * 15 / cycle).min(14) as u16;
    blit_part(g, &sprites::ICON_FLAME, (x, y + f32::from(top)), (0, 14), (top, 14));
}

/// Where a native category's recipe puts its slots, arrow and lines.
fn native_layout(r: &Recipe) -> jei::NativeLayout {
    let chances = r.chances.iter().any(|&c| c < 1.0);
    if r.width > 0 {
        jei::NativeLayout::of_cols(r.inputs.len(), r.outputs.len(), chances, r.width as usize)
    } else {
        jei::NativeLayout::of(r.inputs.len(), r.outputs.len(), chances)
    }
}

/// A chart in a slot's colours: one bar a pixel, the lowest height on the left, the heights
/// under it and a line at 0. Under the pointer, the height and how much there is beside the best.
fn chart(ctx: &Context<'_>, g: &mut Gfx<'_>, c: &crate::api::Chart, r: Rect) -> Option<Tip> {
    let [x, y, w, h] = r;
    fill(g, r, 0xff37_3737);
    fill(g, [x + 1.0, y + 1.0, w - 1.0, h - 1.0], WHITE);
    let [ix, iy, iw, ih] = [x + 1.0, y + 1.0, w - 2.0, h - 2.0];
    fill(g, [ix, iy, iw, ih], 0xff8b_8b8b);
    let n = c.values.len();
    let most = c.values.iter().copied().fold(0.0f32, f32::max).max(f32::MIN_POSITIVE);
    let columns = iw.max(1.0) as usize;
    let at = |column: usize| (column * n / columns).min(n - 1);
    let zero = usize::try_from(-c.from).ok().filter(|z| *z > 0 && *z < n).map(|z| ix + (z * columns / n) as f32);
    for column in 0..columns {
        let to = at(column + 1).max(at(column) + 1);
        let v = c.values[at(column)..to].iter().copied().fold(0.0f32, f32::max);
        let bar = if v > 0.0 { (v / most * (ih - 2.0)).round().max(1.0) } else { 0.0 };
        fill(g, [ix + column as f32, iy + ih - bar, 1.0, bar], GOLD);
    }
    if let Some(zx) = zero {
        fill(g, [zx, iy, 1.0, ih], 0x6000_0000);
        text(g, "0", zx - 2.0, y + h + 2.0, GREY, false);
    }
    let (first, last) = (c.from.to_string(), (c.from + n as i32).to_string());
    text(g, &first, x, y + h + 2.0, GREY, false);
    let lw = width(g, &last);
    text(g, &last, x + w - lw, y + h + 2.0, GREY, false);
    if !inside(ctx.cursor, [ix, iy, iw, ih]) {
        return None;
    }
    let i = at((ctx.cursor.0 - ix).max(0.0) as usize);
    let share = (c.values[i] / most * 100.0).round();
    fill(g, [ctx.cursor.0.floor(), iy, 1.0, ih], 0x80ff_ffff);
    let of = if ctx.ru { "от лучшей высоты" } else { "of the best height" };
    Some(Tip::text(vec![(format!("Y {}", c.from + i as i32), WHITE), (format!("{share}% {of}"), GREY)]))
}

#[allow(clippy::too_many_arguments)]
fn draw_recipe(
    ctx: &Context<'_>,
    g: &mut Gfx<'_>,
    category: Category,
    r: &Recipe,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
) -> (Vec<(Rect, Hit)>, Option<Tip>) {
    let ru = ctx.ru;
    let millis = ctx.millis;
    let mut hits = Vec::new();
    let mut tip = None;
    let empty: Vec<Stack> = Vec::new();
    let input = |i: usize| r.inputs.get(i).unwrap_or(&empty);
    let output = r.outputs.first().unwrap_or(&empty);
    let mut add = |g: &mut Gfx<'_>, hits: &mut Vec<(Rect, Hit)>, stacks: &[Stack], sx: f32, sy: f32, frame: Frame, offset: usize, lines: Vec<(String, u32)>| {
        let t = slot(ctx, g, hits, Slot { stacks, x: x + sx, y: y + sy, frame, offset, lines });
        if t.is_some() {
            tip = t;
        }
    };
    let id_lines = recipe_id_lines(ctx, r);
    let link = r.focus_link(ctx.focus);
    if let Some(layout) = ctx.data.native(category).and_then(|native| native.layout.as_ref()) {
        g.draw.sprite(&layout.sprite, [0.0, 0.0, w, h], [x, y, w, h], None);
        for (index, ([sx, sy], stacks)) in layout.inputs.iter().zip(&r.inputs).enumerate() {
            add(g, &mut hits, stacks, f32::from(*sx), f32::from(*sy), Frame::None, index, Vec::new());
        }
        for ([sx, sy], stacks) in layout.outputs.iter().zip(&r.outputs) {
            add(g, &mut hits, stacks, f32::from(*sx), f32::from(*sy), Frame::None, 0, id_lines.clone());
        }
        for decoration in &r.decorations {
            let [sx, sy] = decoration.position.map(f32::from);
            let [dw, dh] = decoration.size.map(f32::from);
            let rect = [x + sx, y + sy, dw, dh];
            g.draw.sprite(&decoration.sprite, [0.0, 0.0, dw, dh], rect, None);
            if inside(ctx.cursor, rect) && !decoration.tooltip.is_empty() {
                tip = Some(Tip::text(vec![(decoration.tooltip.clone(), WHITE)]));
            }
        }
        return (hits, tip);
    }
    match category {
        Category::Crafting => {
            add(g, &mut hits, output, 95.0, 19.0, Frame::Output, 0, id_lines);
            for i in 0..9 {
                let (c, row) = ((i % 3) as f32, (i / 3) as f32);
                add(g, &mut hits, input(i), c * 18.0 + 1.0, row * 18.0 + 1.0, Frame::Standard, 0, Vec::new());
            }
        }
        Category::Smelting | Category::Smoking | Category::Blasting | Category::Campfire => {
            let fuel_slot = category != Category::Campfire;
            add(g, &mut hits, input(0), 1.0, 1.0, Frame::Standard, 0, Vec::new());
            if fuel_slot && !r.fuel.is_empty() {
                let lines = vec![(jei::tr(ru, "any_fuel").to_owned(), GOLD)];
                add(g, &mut hits, &r.fuel, 1.0, 37.0, Frame::Standard, 0, lines);
            }
            let out_x = w - 21.0;
            let out_y = if fuel_slot { 19.0 } else { 9.0 };
            add(g, &mut hits, output, out_x, out_y, Frame::Output, 0, id_lines);
        }
        Category::Stonecutting => {
            add(g, &mut hits, input(0), 1.0, 9.0, Frame::Standard, 0, Vec::new());
            add(g, &mut hits, output, 61.0, 9.0, Frame::Output, 0, id_lines);
        }
        Category::SmeltingFuel | Category::SmokingFuel | Category::BlastingFuel => {
            add(g, &mut hits, input(0), 1.0, 17.0, Frame::Standard, 0, Vec::new());
        }
        Category::Brewing => {
            blit(g, &sprites::BREWING_BACKGROUND, x, y + 1.0, 1.0);
            blit(g, &sprites::BREWING_HEAT, x + 5.0, y + 30.0, 1.0);
            add(g, &mut hits, input(0), 1.0, 37.0, Frame::None, 0, Vec::new());
            add(g, &mut hits, input(0), 24.0, 44.0, Frame::None, 0, Vec::new());
            add(g, &mut hits, input(0), 47.0, 37.0, Frame::None, 0, Vec::new());
            add(g, &mut hits, input(1), 24.0, 3.0, Frame::None, 0, Vec::new());
            add(g, &mut hits, output, 81.0, 3.0, Frame::Standard, 0, id_lines);
        }
        // The book and the item it makes, or the enchanted item and the one
        // the grindstone gives back, show the same alternative (JEI's focus link).
        Category::Anvil => {
            add(g, &mut hits, &link.input(r, 0), 1.0, 1.0, Frame::Standard, 0, Vec::new());
            add(g, &mut hits, &link.input(r, 1), 50.0, 1.0, Frame::Standard, 0, Vec::new());
            add(g, &mut hits, &link.output(r), 108.0, 1.0, Frame::Standard, 0, Vec::new());
        }
        Category::Grindstone => {
            add(g, &mut hits, &link.input(r, 0), 1.0, 1.0, Frame::Standard, 0, Vec::new());
            add(g, &mut hits, &link.input(r, 1), 1.0, 24.0, Frame::Standard, 0, Vec::new());
            add(g, &mut hits, &link.output(r), 52.0, 13.0, Frame::Output, 0, Vec::new());
        }
        // A trim's base, addition and result show the same alternative (JEI's focus link).
        Category::Smithing => {
            for i in 0..3 {
                add(g, &mut hits, &link.input(r, i), 1.0 + 18.0 * i as f32, 6.0, Frame::Standard, 0, Vec::new());
            }
            add(g, &mut hits, &link.output(r), 91.0, 6.0, Frame::Standard, 0, id_lines);
        }
        Category::Compostable => {
            add(g, &mut hits, input(0), 1.0, 1.0, Frame::Standard, 0, Vec::new());
        }
        // Another mod's (published through `recipe_categories`) or a recipe type no
        // mod describes (read from its JSON): the inputs in rows of
        // three, an arrow, the outputs with their chances, then the lines.
        Category::Native(_) => {
            let layout = native_layout(r);
            for i in 0..r.inputs.len() {
                let (sx, sy) = layout.input(i);
                add(g, &mut hits, input(i), sx + 1.0, sy + 1.0, Frame::Standard, 0, Vec::new());
            }
            for (i, stacks) in r.outputs.iter().enumerate() {
                let (sx, sy) = layout.output(i);
                let by_chance = r.chances.get(i).is_some_and(|&c| c < 1.0);
                let mut lines: Vec<(String, u32)> = r
                    .output_lines
                    .get(i)
                    .map(|l| l.iter().enumerate().map(|(n, t)| (t.clone(), if n == 0 && by_chance { GOLD } else { GREY })).collect())
                    .unwrap_or_default();
                if i == 0 {
                    lines.extend(id_lines.clone());
                }
                add(g, &mut hits, stacks, sx + 1.0, sy + 1.0, Frame::Standard, 0, lines);
            }
        }
    }
    // The widgets and texts, over the slots.
    match category {
        Category::Crafting => {
            blit(g, &sprites::RECIPE_ARROW, x + 61.0, y + 19.0, 1.0);
            if r.shapeless {
                let icon = [x + w - 8.0, y, 8.0, 8.0];
                blit(g, &sprites::ICON_SHAPELESS, icon[0], icon[1], 0.25);
                if inside(ctx.cursor, icon) && tip.is_none() {
                    tip = Some(Tip::text(vec![(jei::tr(ru, "shapeless").to_owned(), WHITE)]));
                }
            }
        }
        Category::Smelting | Category::Smoking | Category::Blasting | Category::Campfire => {
            let fuel_slot = category != Category::Campfire;
            flame(g, x + 1.0, y + 20.0, 300, millis);
            let arrow_x = if w == 82.0 { 26.0 } else { ((w - 24.0) / 2.0).floor() };
            let arrow_y = if fuel_slot { 17.0 } else { 7.0 };
            arrow(g, x + arrow_x, y + arrow_y, r.ticks, millis);
            if fuel_slot && r.experience > 0.0 {
                let t = jei::experience(ru, r.experience);
                let tw = width(g, &t);
                text(g, &t, x + w - tw, y, GREY, false);
            }
            let t = jei::cooking_time(ru, r.ticks);
            let tw = width(g, &t);
            text(g, &t, x + 21.0 + ((w - 42.0 - tw) / 2.0).round(), y + h - 8.0, GREY, false);
        }
        Category::Stonecutting => {
            blit(g, &sprites::RECIPE_ARROW, x + 26.0, y + 9.0, 1.0);
        }
        Category::SmeltingFuel | Category::SmokingFuel | Category::BlastingFuel => {
            flame(g, x + 1.0, y, r.ticks, millis);
            let t = jei::smelt_count(ru, r.ticks, r.item_ticks);
            let tw = width(g, &t);
            text(g, &t, x + 20.0 + ((w - 20.0 - tw) / 2.0).round(), y + 13.0, GREY, false);
        }
        Category::Brewing => {
            // Bubbles rise in 7 frames of 100 ms; the arrow fills over 400 ticks.
            const LEVELS: [u16; 7] = [29, 23, 18, 13, 9, 5, 0];
            let frame = ((millis % 700) / 100) as usize;
            let top = LEVELS[frame.min(6)];
            if top < 28 {
                blit_part(g, &sprites::BREWING_BUBBLES, (x + 9.0, y + 1.0 + f32::from(top)), (0, 11), (top, 28));
            }
            let rows = ((millis % 20_000) * 28 / 20_000).min(27) as u16;
            if rows > 0 {
                blit_part(g, &sprites::BREWING_ARROW, (x + 43.0, y + 3.0), (0, 7), (0, rows));
            }
            let t = jei::brewing_steps_text(ru, r.steps);
            text(g, &t, x + 70.0, y + 28.0, GREY, false);
        }
        Category::Anvil => {
            blit(g, &sprites::RECIPE_PLUS, x + 27.0, y + 3.0, 1.0);
            blit(g, &sprites::RECIPE_ARROW, x + 76.0, y + 1.0, 1.0);
            // The cost of the book shown now (the shown output's).
            let cost = r.costs.get(link.index(r.costs.len(), millis)).copied().unwrap_or(r.cost);
            if cost > 0 {
                let template = tr_or(g, "container.repair.cost", "Enchantment Cost: %1$s");
                let t = template.replace("%1$s", &cost.to_string()).replace("%s", &cost.to_string());
                let tw = width(g, &t);
                let color = if ctx.creative || cost < 40 { GREEN } else { GREEN_ERROR };
                text(g, &t, x + 123.0 - tw, y + 27.0, color, true);
            }
        }
        Category::Grindstone => {
            blit(g, &sprites::RECIPE_ARROW, x + 20.0, y + 12.0, 1.0);
            if r.cost > 0 {
                let t = jei::grindstone_xp(ru, r.cost);
                let tw = width(g, &t);
                text(g, &t, x + 73.0 - tw, y + 43.0, GREEN, true);
            }
        }
        Category::Smithing => {
            blit(g, &sprites::RECIPE_ARROW, x + 61.0, y + 6.0, 1.0);
        }
        Category::Compostable => {
            let t = jei::compost_chance(ru, r.chance);
            let tw = width(g, &t);
            text(g, &t, x + 24.0 + ((96.0 - tw) / 2.0).round(), y + 5.0, GREY, false);
        }
        Category::Native(_) => {
            let layout = native_layout(r);
            if !r.inputs.is_empty() && !r.outputs.is_empty() {
                blit(g, &sprites::RECIPE_ARROW, x + layout.arrow_x, y + layout.arrow_y, 1.0);
            }
            for (i, chance) in r.chances.iter().enumerate() {
                if let Some(t) = jei::chance_percent(*chance) {
                    let (sx, sy) = layout.output(i);
                    let tw = width(g, &t);
                    text(g, &t, x + sx + ((CELL - tw) / 2.0).round(), y + sy + CELL + 1.0, GREY, false);
                }
            }
            for (i, line) in r.lines.iter().enumerate() {
                text(g, &fit(g, line, w), x, y + layout.lines_y + 10.0 * i as f32, GREY, false);
            }
            if let Some(c) = &r.chart {
                let top = y + layout.lines_y + 10.0 * r.lines.len() as f32 + 3.0;
                if let Some(t) = chart(ctx, g, c, [x, top, w, crate::data::CHART_HEIGHT - 14.0]) {
                    tip = Some(t);
                }
            }
        }
    }
    (hits, tip)
}
