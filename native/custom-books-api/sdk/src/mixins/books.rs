use super::{Game, HudBatch, Screen, inside, rgba};
use std::collections::BTreeMap;
use std::sync::{LazyLock, Mutex};

const BUTTON_WIDTH: f32 = 20.0;
const BUTTON_HEIGHT: f32 = 18.0;
const GAP: f32 = 3.0;
const INVENTORY_WIDTH: f32 = 176.0;

pub(crate) struct Appearance {
    pub label: String,
    /// The tooltip color as 0xRRGGBB.
    pub color: u32,
    pub icon: String,
}

#[derive(Clone, Copy)]
pub(crate) struct Book {
    pub appearance: fn(&Game<'_>) -> Option<Appearance>,
    pub press: fn(&mut Game<'_>),
    pub is_open: fn(&Game<'_>) -> bool,
    pub close: fn(&mut Game<'_>),
}

static BOOKS: LazyLock<Mutex<BTreeMap<&'static str, Book>>> = LazyLock::new(Mutex::default);

/// Register once from a client mixin before this API draws the inventory books.
/// The same ID is idempotent, and IDs also give the buttons a stable order.
pub(crate) fn register(id: &'static str, book: Book) {
    BOOKS.lock().unwrap().entry(id).or_insert(book);
}

pub(super) fn personal_inventory(game: &Game<'_>) -> bool {
    game.screen == Screen::Inventory
        && game.container.is_none()
        && game.craft_size == 2
        && !game.mount_active()
        && game.station.is_none()
        && game.native_screen_height().is_none()
}

fn books() -> Vec<Book> {
    BOOKS.lock().unwrap().values().copied().collect()
}

fn buttons(game: &Game<'_>, batch: &HudBatch) -> Vec<(Book, Appearance, f32, f32)> {
    let (ox, oy) = game.inventory_origin(batch);
    let vanilla_slot = usize::from(game.active_book().is_some());
    let narrow_overlay = game.book_covers_menu(batch.width);
    books()
        .into_iter()
        .filter_map(|book| (book.appearance)(game).map(|appearance| (book, appearance)))
        .enumerate()
        .map(|(index, (book, appearance))| {
            let index = index + vanilla_slot;
            let stride = BUTTON_WIDTH + GAP;
            let (x, y) = if !narrow_overlay && index < 3 {
                (
                    ox + 104.0 + index as f32 * stride,
                    (batch.height / 2.0).floor() - 22.0,
                )
            } else {
                let index = if narrow_overlay {
                    index - vanilla_slot
                } else {
                    index - 3
                };
                let columns = (INVENTORY_WIDTH / stride) as usize;
                (
                    ox + (index % columns) as f32 * stride,
                    oy + 168.0 + (index / columns) as f32 * (BUTTON_HEIGHT + GAP),
                )
            };
            (book, appearance, x, y)
        })
        .collect()
}

pub(super) fn draw(game: &Game<'_>, batch: &mut HudBatch) {
    if !personal_inventory(game) {
        return;
    }
    let atlas = &game.gui.atlas;
    let mut tooltip = None;
    for (_, appearance, x, y) in buttons(game, batch) {
        let hover = inside(game.cursor.pixel(), x, y, BUTTON_WIDTH, BUTTON_HEIGHT);
        batch.sprite(
            atlas,
            if hover {
                "gui/sprites/recipe_book/button_highlighted"
            } else {
                "gui/sprites/recipe_book/button"
            },
            x,
            y,
        );
        batch.fill(atlas, x + 2., y + 1., 16., 16., rgba(139, 139, 139, 255));
        if let Some(rect) = atlas.sprites.get(&appearance.icon).copied() {
            batch.rect_uv(x + 2., y + 1., 16., 16., rect, u32::MAX);
        }
        if hover {
            let color = appearance.color;
            tooltip = Some((
                appearance.label,
                rgba((color >> 16) as u8, (color >> 8) as u8, color as u8, 255),
            ));
        }
    }
    if let Some(line) = tooltip {
        game.draw_tooltip_lines(batch, &[line], game.cursor.pixel().0, game.cursor.pixel().1);
    }
}

pub(super) fn click(game: &mut Game<'_>, right: bool) -> bool {
    if !personal_inventory(game) {
        return false;
    }
    let Some(batch) = game.batch_for_size() else {
        return false;
    };
    let candidates = buttons(game, &batch);
    if let Some((book, _, _, _)) = candidates
        .into_iter()
        .find(|(_, _, x, y)| inside(game.cursor.pixel(), *x, *y, BUTTON_WIDTH, BUTTON_HEIGHT))
    {
        if !right && game.carried.is_none() {
            if !((book.is_open)(game)) {
                for other in books() {
                    if (other.is_open)(game) {
                        (other.close)(game);
                    }
                }
            }
            if let Some(vanilla) = game.active_book()
                && game.book_open(vanilla)
            {
                game.level.recipe_book.open[vanilla.index()] = false;
                game.recipe_ui.reset_screen();
                game.send_book_settings(vanilla);
                game.build_screen();
            }
            (book.press)(game);
        }
        game.inv_clicks.skip_release();
        return true;
    }
    if let Some(vanilla) = game.active_book() {
        let (ox, _) = game.inventory_origin(&batch);
        let (x, y) = game.book_button_pos(vanilla, ox, &batch);
        if inside(game.cursor.pixel(), x, y, BUTTON_WIDTH, BUTTON_HEIGHT) {
            for book in books() {
                if (book.is_open)(game) {
                    (book.close)(game);
                    game.inv_clicks.skip_release();
                }
            }
        }
    }
    false
}
