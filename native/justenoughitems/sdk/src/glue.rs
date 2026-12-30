// Just Enough Items for Horizon: the game's side. The state the overlays keep,
// the player's mouse and keys on container screens (the `screen_*_pre` hooks,
// which only read the game), and what changes the game (giving items, moving a
// recipe into the crafting grid, opening another mod's lookup), done at the next
// `render_frame_pre`, which may change it. `view` draws the state.
use crate::api;
use crate::data::{self, Data, NativeInfo, Signature};
use crate::runtime::{self as jei, Bookmarks, Category, Lookup, Query, Rect, Recipe, Settings};
use mod_api::{
    ClientHost, ConfigPath, ItemResource, ItemStack, MenuClick, MenuRef, MouseButton, ScreenView, Text, TooltipElement,
};
use mod_api::client::widgets::{TextField, WidgetId, Widgets};
use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::Mutex;
use std::time::Instant;

/// GLFW's modifier bits.
const SHIFT: u32 = 1;
const CONTROL: u32 = 2;
/// The search box takes at most this many characters (JEI's 128).
const SEARCH_MAX: usize = 128;

/// What a part of the overlays is, for the clicks and keys over it.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Hit {
    /// An ingredient of the list, the bookmarks, a recipe or a catalyst.
    List(u32),
    Bookmark(u32),
    Slot(u32),
    Catalyst(u32),
    ListPage(i32),
    BookmarkPage(i32),
    /// Shows or hides the bookmarks.
    BookmarkButton,
    Search,
    Config,
    /// The recipes screen: a tab, the tab arrows, the category title and its
    /// arrows, the page arrows, a recipe's "+" button.
    Tab(usize),
    TabPage(i32),
    Title,
    CategoryTurn(i32),
    RecipePage(i32),
    Transfer(usize),
    /// Somewhere else on an overlay: the click goes nowhere.
    Area,
}

/// What changes the game, done at the next frame.
#[derive(Clone, Debug)]
pub enum Action {
    Give { id: u32, count: u32 },
    Transfer { recipe: usize, all: bool },
}

/// The screen another mod's lookup opened the inventory over: it comes back
/// when the recipes screen closes, as the screen before JEI's recipes GUI.
#[derive(Clone, Debug)]
enum ReturnTo {
    /// The world, with no screen.
    Playing,
    /// A mod's own screen.
    ModScreen(String),
}

pub struct State {
    pub data: Option<Data>,
    pub settings: Option<Settings>,
    pub bookmarks: Option<Bookmarks>,
    /// The search box (a game text field, drawn without its border on JEI's).
    pub search: Widgets,
    search_id: WidgetId,
    /// The list as the search leaves it; None when it needs working out.
    pub filtered: Option<Vec<u32>>,
    filtered_for: String,
    pub list_page: usize,
    pub bookmark_page: usize,
    pub recipes: jei::Screen,
    /// The recipes shown per page the last frame, for the page keys.
    pub per_page: usize,
    /// The cells of a page of the ingredient list and of the bookmarks the last
    /// frame (a page's room, not what the last page holds).
    pub list_per: usize,
    pub bookmark_per: usize,
    /// The first tab of the tab row shown.
    pub tab_scroll: usize,
    /// The parts drawn the last frame, for the mouse.
    pub hits: Vec<(Rect, Hit)>,
    pub pending: Vec<Action>,
    pub started: Option<Instant>,
    /// Buttons whose press an overlay took, so their release is taken too.
    pressed: [bool; 8],
    /// A line shown over the overlays for a moment (a give that failed).
    pub note: Option<(String, Instant)>,
    /// The language the labels are in.
    pub ru: bool,
    /// The search text the list's page was last kept for.
    paged_for: String,
    return_to: Option<ReturnTo>,
    /// The open screen, as the last frame saw it.
    pub screen_rect: Rect,
    /// The open crafting grid's size (2 on the inventory, 3 on a crafting
    /// table), None elsewhere: where "+" works.
    pub craft: Option<usize>,
    /// That grid is a mod menu's (`MOD_GRIDS`): the server fills it, by the recipe's id.
    pub by_id: bool,
    pub creative: bool,
    /// F3+H's advanced tooltips.
    pub advanced: bool,
    pub shift: bool,
    /// A stack is on the pointer: JEI shows no tooltip.
    pub carrying: bool,
    /// JEI's tooltip this frame, drawn at `screen_render_post`.
    pub tip: Option<crate::view::Tip>,
    /// The overlays were drawn on the open screen this frame.
    pub shown: bool,
    /// Bumped when the game's recipes arrive or reload: the tables are made again.
    pub recipes_version: u64,
}

impl Default for State {
    fn default() -> Self {
        let mut search = Widgets::new();
        let mut field = TextField::new([0.0, 0.0, 0.0, 0.0], SEARCH_MAX);
        field.bordered = false;
        let search_id = search.add_text_field(field);
        State {
            data: None,
            settings: None,
            bookmarks: None,
            search,
            search_id,
            filtered: None,
            filtered_for: String::new(),
            list_page: 0,
            bookmark_page: 0,
            recipes: jei::Screen::default(),
            per_page: 0,
            list_per: 0,
            bookmark_per: 0,
            tab_scroll: 0,
            hits: Vec::new(),
            pending: Vec::new(),
            started: None,
            pressed: [false; 8],
            note: None,
            ru: false,
            paged_for: String::new(),
            return_to: None,
            screen_rect: [0.0; 4],
            craft: None,
            by_id: false,
            creative: false,
            advanced: false,
            shift: false,
            carrying: false,
            tip: None,
            shown: false,
            recipes_version: 0,
        }
    }
}

impl State {
    /// True once each time the search text changes (the list goes back to its
    /// first page).
    pub fn filtered_text_changed(&mut self) -> bool {
        let text = self.search_text();
        if text == self.paged_for {
            return false;
        }
        self.paged_for = text;
        true
    }
    pub fn search_text(&self) -> String {
        self.search.text_field(self.search_id).map_or_else(String::new, |f| f.value().to_owned())
    }
    fn search_focused(&self) -> bool {
        self.search.focused() == Some(self.search_id)
    }
    fn unfocus_search(&mut self, host: &dyn ClientHost) {
        if self.search_focused() {
            self.search.set_focus(host, None);
        }
    }
}

thread_local! {
    static STATE: RefCell<State> = RefCell::new(State::default());
}

/// Runs `f` on the state; None while it is in use.
pub fn with<R>(f: impl FnOnce(&mut State) -> R) -> Option<R> {
    STATE.with(|s| s.try_borrow_mut().ok().map(|mut s| f(&mut s)))
}

pub fn on(host: &dyn ClientHost) -> bool {
    host.on(jei::ID)
}

/// The game's language is Russian.
pub fn russian(host: &dyn ClientHost) -> bool {
    host.client_session().client_language().is_some_and(|l| jei::russian(&l))
}

// ---- mods and their names ------------------------------------------------------------

/// The loaded mods' namespaces with each mod's id and name, kept at registration.
static MOD_NAMES: Mutex<Vec<(String, String, String)>> = Mutex::new(Vec::new());

pub fn keep_mod_names(mods: &mod_api::LoadedMods) {
    let mut out = Vec::new();
    for m in mods.iter() {
        let name = if m.name().is_empty() { jei::mod_display_name(m.id()) } else { m.name().to_owned() };
        out.push((m.id().to_owned(), m.id().to_owned(), name.clone()));
        for ns in m.namespaces() {
            if ns != m.id() {
                out.push((ns.to_owned(), m.id().to_owned(), name.clone()));
            }
        }
    }
    if let Ok(mut v) = MOD_NAMES.lock() {
        *v = out;
    }
}

/// The installed mod a namespace belongs to (its id, then its name): the one
/// with that namespace, or whose id starts with it.
fn installed_mod(ns: &str) -> Option<(String, String)> {
    if ns == "minecraft" {
        return None;
    }
    let v = MOD_NAMES.lock().ok()?;
    v.iter()
        .find(|(n, _, _)| n == ns)
        .or_else(|| v.iter().find(|(_, id, _)| id.starts_with(ns)))
        .map(|(_, id, name)| (id.clone(), name.clone()))
}

/// Whether the mod with this id is installed.
pub fn has_mod(id: &str) -> bool {
    MOD_NAMES.lock().is_ok_and(|v| v.iter().any(|(_, mod_id, _)| mod_id == id))
}

/// A namespace's mod name, else the namespace in words.
pub fn mod_name(ns: &str) -> String {
    if ns == "minecraft" {
        return "Minecraft".to_owned();
    }
    installed_mod(ns).map_or_else(|| jei::mod_display_name(ns), |(_, name)| name)
}

/// The id of the installed mod a namespace belongs to, for `@` search.
pub fn installed_mod_id(ns: &str) -> Option<String> {
    installed_mod(ns).map(|(id, _)| id)
}

/// The mod a stack comes from (its creator mod, else its item's namespace).
pub fn namespace(host: &dyn ClientHost, stack: &ItemStack) -> String {
    ItemResource::of(stack).creator_mod_id(host).unwrap_or_else(|| {
        let id = stack.item().id(host);
        id.split(':').next().unwrap_or("minecraft").to_owned()
    })
}

/// The mod a category comes from, as the tab's tooltip names it.
pub fn native_mod_name(info: &NativeInfo) -> String {
    mod_name(info.id.split(':').next().unwrap_or("minecraft"))
}

/// A stack's tooltip as the game writes it (name first), its images left out.
pub fn stack_tooltip(host: &dyn ClientHost, stack: &ItemStack, advanced: bool) -> Vec<Text> {
    ItemResource::of(stack)
        .tooltip(host, advanced, false)
        .unwrap_or_default()
        .into_iter()
        .filter_map(|e| match e {
            TooltipElement::Text(text, _) => Some(text),
            _ => None,
        })
        .collect()
}

// ---- settings and bookmarks --------------------------------------------------------

pub fn settings(host: &dyn ClientHost, state: &mut State) -> Settings {
    if state.settings.is_none() {
        state.settings = Some(Settings::read(|k| host.setting(jei::ID, k)));
    }
    state.settings.unwrap_or_default()
}

fn set_setting(host: &dyn ClientHost, state: &mut State, key: &str, on: bool) {
    let mut s = settings(host, state);
    s.set(key, on);
    set_settings(host, state, s);
}

/// Keeps new settings (the config screen's, a key's): every key whose value
/// changed is written.
pub fn set_settings(host: &dyn ClientHost, state: &mut State, new: Settings) {
    let old = settings(host, state).stored();
    for (key, value) in new.stored() {
        if !old.contains(&(key, value)) {
            host.set_setting(jei::ID, key, value);
        }
    }
    state.settings = Some(new);
    state.filtered = None;
}

fn bookmarks_path() -> Option<ConfigPath> {
    ConfigPath::new(&format!("{}/bookmarks.txt", jei::ID)).ok()
}

pub fn bookmarks_of<'a>(host: &dyn ClientHost, state: &'a mut State) -> &'a mut Bookmarks {
    state.bookmarks.get_or_insert_with(|| {
        bookmarks_path()
            .and_then(|p| host.config_files().read(&p).ok())
            .and_then(|b| String::from_utf8(b).ok())
            .map(|t| Bookmarks::parse(&t))
            .unwrap_or_default()
    })
}

/// The bookmarks as the last read left them (the view reads them only).
pub fn bookmarks(state: &mut State) -> &mut Bookmarks {
    state.bookmarks.get_or_insert_with(Bookmarks::default)
}

fn save_bookmarks(host: &dyn ClientHost, state: &mut State) {
    let text = bookmarks_of(host, state).write();
    if let Some(p) = bookmarks_path() {
        let _ = host.config_files().write(&p, text.as_bytes());
    }
}

fn toggle_bookmark(host: &dyn ClientHost, state: &mut State, id: u32) {
    let Some(key) = state.data.as_ref().and_then(|d| d.ingredient(id)).map(|i| i.key.clone()) else {
        return;
    };
    let front = settings(host, state).bookmarks_front;
    bookmarks_of(host, state).toggle(&key, front);
    save_bookmarks(host, state);
}

/// Clears the bookmarks (the config screen's button).
pub fn clear_bookmarks(host: &dyn ClientHost, state: &mut State) {
    bookmarks_of(host, state).keys.clear();
    save_bookmarks(host, state);
}

// ---- the tables ---------------------------------------------------------------------

/// Makes the tables when a world is open and what they were made from moved.
fn sync(host: &dyn ClientHost) {
    let language = host.client_session().client_language().unwrap_or_default();
    let recipes = with(|s| s.recipes_version).unwrap_or(0);
    let signature = Signature { language, categories: api::version(), recipes };
    let fresh = with(|s| s.data.as_ref().is_some_and(|d| d.signature == signature)).unwrap_or(true);
    if fresh {
        return;
    }
    let data = data::build(host, signature);
    let ru = russian(host);
    with(|s| {
        bookmarks_of(host, s);
        s.data = Some(data);
        s.recipes.close();
        s.filtered = None;
        s.ru = ru;
    });
}

/// The world is gone: the tables go with it.
pub fn forget() {
    with(|s| {
        s.data = None;
        s.recipes.close();
        s.filtered = None;
        s.return_to = None;
    });
}

/// The recipe types the server sent last (`recipes_received`).
static RECEIVED: Mutex<Vec<String>> = Mutex::new(Vec::new());

pub fn received_types() -> Vec<String> {
    RECEIVED.lock().map(|v| v.clone()).unwrap_or_default()
}

/// The game's recipes arrived (the types the server sent) or went.
pub fn recipes_changed(types: &[String]) {
    if let Ok(mut v) = RECEIVED.lock() {
        *v = types.to_vec();
    }
    with(|s| s.recipes_version += 1);
}

/// Each listed ingredient's tooltip below its name, lowercased.
fn tooltips(host: &dyn ClientHost, data: &Data, advanced: bool) -> Vec<String> {
    let mut listed = vec![false; data.ingredients.len()];
    for &id in &data.list {
        listed[id as usize] = true;
    }
    data.ingredients
        .iter()
        .zip(listed)
        .map(|(i, listed)| {
            if !listed {
                return String::new();
            }
            stack_tooltip(host, &i.stack, advanced)
                .iter()
                .skip(1)
                .filter_map(|t| host.text_string(t).ok())
                .map(|t| t.to_lowercase())
                .collect::<Vec<_>>()
                .join("\n")
        })
        .collect()
}

/// The list as the search box's text leaves it.
pub fn filtered(host: &dyn ClientHost, state: &mut State) -> Vec<u32> {
    let text = state.search_text();
    if let Some(f) = &state.filtered
        && state.filtered_for == text
    {
        return f.clone();
    }
    let modes = settings(host, state).modes();
    let query = Query::parse(&text, &modes);
    let advanced = state.advanced;
    let Some(data) = state.data.as_mut() else {
        return Vec::new();
    };
    if query.needs_tooltips(&modes) && data.tooltips.is_none() {
        data.tooltips = Some(tooltips(host, data, advanced));
    }
    let out: Vec<u32> = data
        .list
        .iter()
        .copied()
        .filter(|&id| {
            let i = &data.ingredients[id as usize];
            let s = jei::Searchable {
                name: &i.lower_name,
                mod_name: &i.lower_mod,
                mod_id: &i.mod_ids,
                id: &i.lower_id,
                tags: i.tags(),
                tabs: &[],
                tooltip: data.tooltips.as_ref().and_then(|t| t.get(id as usize)).map(String::as_str),
            };
            query.matches(&s, &modes)
        })
        .collect();
    state.filtered_for = text;
    state.filtered = Some(out.clone());
    out
}

/// The search box's text field.
pub fn search_box(state: &mut State) -> &mut TextField {
    let id = state.search_id;
    state.search.text_field_mut(id).expect("the search box is made with the state")
}

/// The text field inside JEI's search background: the game's unbordered field
/// at the 4 pixels and the line's middle a bordered one keeps.
pub fn search_field_rect(r: Rect) -> Rect {
    [r[0] + 4.0, r[1] + ((r[3] - 8.0) / 2.0).floor(), (r[2] - 8.0).max(0.0), 8.0]
}

// ---- the frame ----------------------------------------------------------------------

/// The local player's open menu.
fn menu(host: &dyn ClientHost) -> Option<MenuRef> {
    host.local_player()?.container_menu(host)
}

/// Mod menus with a crafting grid of the game's own kind, which may draw on more than the player's
/// inventory: the Kappa Terminal takes the items from its network.
const MOD_GRIDS: [&str; 1] = ["kappa_tech:kappa_terminal"];

/// What the screen hooks need of the game this frame, read once.
pub fn observe(host: &dyn ClientHost, screen: &ScreenView<'_>, state: &mut State) {
    state.screen_rect = screen.rect;
    state.by_id = screen.id == "inventory" && screen.menu.is_some_and(|m| MOD_GRIDS.contains(&m));
    state.craft = match (screen.id, screen.menu) {
        _ if state.by_id => Some(3),
        ("inventory", Some("minecraft:crafting")) => Some(3),
        ("inventory", None) if screen.slots == 46 => Some(2),
        _ => None,
    };
    let player = host.local_player();
    state.creative = player.is_some_and(|p| p.is_creative(host).unwrap_or(false));
    state.advanced = host.gui_options().advanced_item_tooltips;
    state.shift = host.modifiers().shift();
    state.carrying = menu(host).and_then(|m| m.carried(host)).flatten().is_some();
}

/// Whether JEI's overlays belong on this screen.
pub fn screen_shown(host: &dyn ClientHost, screen: &ScreenView<'_>) -> bool {
    on(host) && matches!(screen.id, "inventory" | "creative")
}

/// Once a frame with the game to change (`render_frame_pre`): the tables, the
/// lookups other mods asked for, and what the screen hooks asked.
pub fn frame(host: &mut dyn ClientHost) {
    if !on(host) {
        return;
    }
    if host.local_player().is_none() {
        forget();
        return;
    }
    sync(host);
    let open = container_open(host);
    if !open {
        let h: &dyn ClientHost = host;
        with(|s| {
            s.recipes.close();
            s.unfocus_search(h);
            s.shown = false;
        });
    }
    lookup(host);
    come_back(host);
    let actions = with(|s| std::mem::take(&mut s.pending)).unwrap_or_default();
    for action in actions {
        match action {
            Action::Give { id, count } => give(host, id, count),
            Action::Transfer { recipe, all } => transfer(host, recipe, all),
        }
    }
}

/// A container screen (or the creative inventory) is open.
fn container_open(host: &dyn ClientHost) -> bool {
    host.observed_screen_id().is_some_and(|s| matches!(s.id.as_str(), "inventory" | "creative"))
}

/// The key the game's inventory key is bound to is `key` (`key.keyboard.e`).
pub fn is_inventory_key(host: &dyn ClientHost, key: &str) -> bool {
    let Some(name) = key.rsplit('.').next() else { return false };
    host.mapping("key.inventory")
        .ok()
        .flatten()
        .and_then(|m| host.text_string(&m.label).ok())
        .is_some_and(|label| label.eq_ignore_ascii_case(name))
}

/// Cheat mode: a creative player takes a plain item as from the creative
/// inventory; anything else is `/give`, which the server allows operators.
fn give(host: &mut dyn ClientHost, id: u32, count: u32) {
    let Some((stack, key, max)) = with(|s| {
        s.data.as_ref().and_then(|d| d.ingredient(id)).map(|i| (i.stack.clone(), i.key.clone(), i.max_stack))
    })
    .flatten() else {
        return;
    };
    let count = count.clamp(1, max);
    let creative = with(|s| s.creative).unwrap_or(false);
    let result = if creative && crate::stacks::is_plain(&stack) {
        host.give(stack.item(), count)
    } else {
        host.send_chat(&format!("/give @s {key} {count}"))
    };
    if let Err(e) = result {
        with(|s| s.note = Some((e, Instant::now())));
    }
}

/// The "+" button: the recipe's items moved into the open crafting grid by
/// ordinary slot clicks, as a player would move them, so it works on any
/// server; `all` (Shift) fills it as many times as the items allow. The grid's
/// old contents go back to the inventory first. JEI goes back to the crafting
/// screen once the items are in.
fn transfer(host: &mut dyn ClientHost, recipe: usize, all: bool) {
    let asked = with(|s| s.by_id.then(|| s.data.as_ref()?.index.recipes.get(recipe).map(|r| r.id.clone()))).flatten();
    if let Some(id) = asked {
        if let Some(id) = id.filter(|id| !id.is_empty()) {
            with(|s| s.recipes.close());
            host.transfer_recipe_id(&id, all);
        }
        return;
    }
    let Some((cells, keys_max, size)) = with(|s| {
        let data = s.data.as_ref()?;
        let r = data.index.recipes.get(recipe)?;
        let cells: Vec<Vec<String>> = r
            .inputs
            .iter()
            .map(|slot| slot.iter().filter_map(|st| data.ingredient(st.id).map(|i| i.key.clone())).collect())
            .collect();
        let max: HashMap<String, u32> = data.ingredients.iter().map(|i| (i.key.clone(), i.max_stack)).collect();
        Some((cells, max, s.craft?))
    })
    .flatten() else {
        return;
    };
    let note = |key: &str| {
        with(|s| s.note = Some((jei::tr(s.ru, key).to_owned(), Instant::now())));
    };
    let Some(menu) = menu(host) else { return };
    let h: &dyn ClientHost = host;
    if menu.carried(h).flatten().is_some() {
        note("no_room");
        return;
    }
    // The grid's slots and the inventory's, in the menu's order: the crafting
    // table's grid is 1-9 and its inventory 10-45; the inventory's grid 1-4 and
    // its inventory 9-44.
    let (grid0, inv) = if size == 3 { (1usize, 10usize..46) } else { (1usize, 9usize..45) };
    let grid_slot = |i: usize| {
        let (row, col) = (i / 3, i % 3);
        (row < size && col < size).then_some(grid0 + row * size + col)
    };
    let mut plan: Vec<(usize, &Vec<String>)> = Vec::new();
    for (i, keys) in cells.iter().enumerate() {
        if keys.is_empty() {
            continue;
        }
        let Some(slot) = grid_slot(i) else {
            note("too_large");
            return;
        };
        plan.push((slot, keys));
    }
    let key_at = |host: &dyn ClientHost, slot: usize| menu.slot(host, slot).flatten().map(|st| (data::plain_key(host, &st), st.count()));
    // The grid back into the inventory.
    let grid: Vec<usize> = (0..size * size).map(|i| grid0 + (i / size) * size + i % size).collect();
    for &slot in &grid {
        if key_at(host, slot).is_some() {
            menu.click(host, &[MenuClick::QuickMove { slot }]);
        }
    }
    if grid.iter().any(|&slot| key_at(host, slot).is_some()) {
        note("no_room");
        return;
    }
    // What the inventory holds, by key.
    let mut have: HashMap<String, u32> = HashMap::new();
    for slot in inv.clone() {
        if let Some((key, count)) = key_at(host, slot) {
            *have.entry(key).or_default() += count;
        }
    }
    // Each cell's item: the first that is there for every cell using it.
    let mut uses: HashMap<String, u32> = HashMap::new();
    let mut chosen: Vec<(usize, String)> = Vec::new();
    for (slot, keys) in &plan {
        let Some(key) = keys.iter().find(|k| have.get(*k).copied().unwrap_or(0) > uses.get(*k).copied().unwrap_or(0)) else {
            note("missing");
            return;
        };
        *uses.entry(key.clone()).or_default() += 1;
        chosen.push((*slot, key.clone()));
    }
    let times = if all {
        uses.iter().map(|(k, n)| (have[k] / n).min(keys_max.get(k).copied().unwrap_or(64))).min().unwrap_or(1).max(1)
    } else {
        1
    };
    for (cell, key) in chosen {
        let mut left = times;
        for source in inv.clone() {
            if left == 0 {
                break;
            }
            if key_at(host, source).is_none_or(|(k, _)| k != key) {
                continue;
            }
            menu.click(host, &[MenuClick::Pickup { slot: Some(source), button: MouseButton::Left }]);
            let mut placed = 0;
            while placed < left {
                let Some(carried) = menu.carried(host).flatten().map(|c| c.count()) else { break };
                // The whole held stack when it all goes, else one at a time.
                if carried <= left - placed {
                    menu.click(host, &[MenuClick::Pickup { slot: Some(cell), button: MouseButton::Left }]);
                    placed += carried;
                } else {
                    menu.click(host, &[MenuClick::Pickup { slot: Some(cell), button: MouseButton::Right }]);
                    placed += 1;
                }
            }
            if menu.carried(host).flatten().is_some() {
                menu.click(host, &[MenuClick::Pickup { slot: Some(source), button: MouseButton::Left }]);
            }
            left -= placed;
        }
    }
    with(|s| s.recipes.close());
}

/// Whether the "+" button can move this recipe here: a crafting recipe on a
/// crafting table, or on the inventory when every item falls in its 2x2.
pub fn can_transfer(craft: Option<usize>, recipe: &Recipe) -> bool {
    let Some(size) = craft else { return false };
    recipe.category() == Category::Crafting
        && recipe.inputs.iter().enumerate().all(|(i, slot)| slot.is_empty() || (i / 3 < size && i % 3 < size))
}

/// Opens the recipes screen on `lookup`; nothing when it has no recipes.
pub fn open(host: &dyn ClientHost, state: &mut State, lookup: Lookup) {
    let Some(data) = state.data.as_ref() else {
        return;
    };
    if state.recipes.open(&data.index, lookup) {
        state.tab_scroll = 0;
        state.unfocus_search(host);
    }
}

/// A stack another mod asked JEI to show (`show_recipes`): its recipes or its
/// uses. Away from a container screen the inventory opens under the recipes
/// screen, and the screen before comes back when it closes.
fn lookup(host: &mut dyn ClientHost) {
    let Some((key, lookup)) = api::take_lookup() else { return };
    let h: &dyn ClientHost = host;
    let found = with(|s| {
        let data = s.data.as_ref()?;
        let id = data
            .ingredient_by_key(&key)
            .or_else(|| crate::stacks::stack_of(h, &key).and_then(|st| data.id_of(h, &st)))?;
        let lookup = match lookup {
            Lookup::Uses(_) => Lookup::Uses(id),
            _ => Lookup::Recipes(id),
        };
        (!data.index.lookup(lookup).is_empty()).then_some(lookup)
    })
    .flatten();
    let Some(lookup) = found else { return };
    if !container_open(host) {
        let before = match host.mod_screen() {
            Some(id) => ReturnTo::ModScreen(id.to_owned()),
            None => ReturnTo::Playing,
        };
        if host.mod_screen().is_some() {
            host.close_screen();
        }
        if !host.open_inventory() {
            return;
        }
        with(|s| s.return_to = Some(before));
    }
    let h: &dyn ClientHost = host;
    with(|s| open(h, s, lookup));
}

/// The recipes screen a lookup opened is closed: the screen before comes back.
fn come_back(host: &mut dyn ClientHost) {
    let Some(back) = with(|s| if s.return_to.is_some() && !s.recipes.is_open() { s.return_to.take() } else { None }).flatten() else {
        return;
    };
    host.close_screen();
    if let ReturnTo::ModScreen(id) = back {
        host.mod_screen_open(&id);
    }
}

fn hit_at(state: &State, p: (f32, f32)) -> Option<Hit> {
    state.hits.iter().rev().find(|(r, _)| jei::inside(p, *r)).map(|(_, h)| *h)
}

/// The stack in the screen's slot under the pointer: the menu's slot with its
/// components, else the creative inventory's item.
fn hovered_stack(host: &dyn ClientHost, at: (f32, f32)) -> Option<ItemStack> {
    if let Some(menu) = menu(host)
        && let Some(boxes) = menu.slot_boxes(host)
    {
        let slot = boxes.iter().position(|b| b.is_some_and(|b| at.0 >= b[0] && at.1 >= b[1] && at.0 < b[0] + b[2] && at.1 < b[1] + b[3]));
        if let Some(slot) = slot {
            return menu.slot(host, slot).flatten();
        }
    }
    host.screen_hovered_item().map(ItemStack::of)
}

/// A mouse button over a container screen (`screen_mouse_button_pressed_pre`):
/// true when an overlay took it.
pub fn pressed(host: &dyn ClientHost, screen: &ScreenView<'_>, button: i32, modifiers: u32) -> bool {
    if !screen_shown(host, screen) {
        return false;
    }
    let p = (screen.mouse[0], screen.mouse[1]);
    let shift = modifiers & SHIFT != 0;
    let control = modifiers & CONTROL != 0;
    with(|s| {
        if !s.shown {
            return false;
        }
        let hit = hit_at(s, p);
        let covered = s.recipes.is_open();
        if hit != Some(Hit::Search) {
            s.unfocus_search(host);
        }
        let Some(hit) = hit else {
            // The recipes screen covers the container: nothing under it is clicked.
            if covered {
                take_press(s, button);
                return true;
            }
            return false;
        };
        take_press(s, button);
        if button > 1 && !matches!(hit, Hit::List(_) | Hit::Bookmark(_)) {
            return true;
        }
        let right = button == 1;
        match hit {
            Hit::List(id) => {
                if settings(host, s).cheat {
                    let max = s.data.as_ref().and_then(|d| d.ingredient(id)).map_or(64, |i| i.max_stack);
                    s.pending.push(Action::Give { id, count: if right { 1 } else { max } });
                } else if button <= 1 {
                    open(host, s, if right { Lookup::Uses(id) } else { Lookup::Recipes(id) });
                }
            }
            Hit::Bookmark(id) | Hit::Slot(id) | Hit::Catalyst(id) => {
                if button <= 1 {
                    open(host, s, if right { Lookup::Uses(id) } else { Lookup::Recipes(id) });
                }
            }
            Hit::ListPage(d) => {
                let len = s.filtered.as_ref().map_or(0, Vec::len);
                s.list_page = jei::turn(s.list_page, d, jei::pages(len, s.list_per.max(1)));
            }
            Hit::BookmarkPage(d) => {
                let per = s.bookmark_per;
                let len = bookmarks(s).keys.len();
                s.bookmark_page = jei::turn(s.bookmark_page, d, jei::pages(len, per.max(1)));
            }
            Hit::BookmarkButton => {
                if !bookmarks(s).keys.is_empty() {
                    let shown = !settings(host, s).bookmarks;
                    set_setting(host, s, "bookmarks", shown);
                }
            }
            Hit::Search => {
                let id = s.search_id;
                if right {
                    search_box(s).set_value("");
                    s.search.set_focus(host, Some(id));
                } else {
                    // The press lands in the field, however near the background's edge.
                    let r = search_box(s).rect;
                    let at = [p.0.clamp(r[0], r[0] + r[2] - 0.5), r[1] + 1.0];
                    s.search.mouse_pressed(host, at, 0, modifiers);
                }
            }
            Hit::Config => {
                if control {
                    let cheat = !settings(host, s).cheat;
                    set_setting(host, s, "cheat", cheat);
                } else {
                    crate::options::ask("");
                }
            }
            Hit::Tab(t) => s.recipes.select_tab(t),
            Hit::TabPage(d) => {
                let per = s.tab_scroll.max(1);
                let pages = s.recipes.tabs.len().div_ceil(per);
                let page = jei::turn(s.recipes.tab / per, d, pages);
                s.recipes.select_tab(page * per);
            }
            Hit::Title => {
                if let Some(c) = s.recipes.category()
                    && let Some(data) = s.data.as_ref()
                {
                    s.recipes.open(&data.index, Lookup::Category(c));
                }
            }
            Hit::CategoryTurn(d) => s.recipes.turn_tab(d),
            Hit::RecipePage(d) => {
                let per = s.per_page.max(1);
                s.recipes.turn_page(d, per);
            }
            Hit::Transfer(recipe) => s.pending.push(Action::Transfer { recipe, all: shift }),
            Hit::Area => {}
        }
        true
    })
    .unwrap_or(false)
}

fn take_press(state: &mut State, button: i32) {
    if let Some(p) = state.pressed.get_mut(button.clamp(0, 7) as usize) {
        *p = true;
    }
}

/// A mouse button let go (`screen_mouse_button_released_pre`): taken when its
/// press was.
pub fn released(host: &dyn ClientHost, screen: &ScreenView<'_>, button: i32) -> bool {
    if !screen_shown(host, screen) {
        return false;
    }
    with(|s| {
        s.search.mouse_released(button);
        s.pressed.get_mut(button.clamp(0, 7) as usize).is_some_and(|p| std::mem::replace(p, false))
    })
    .unwrap_or(false)
}

/// The pointer dragged with a button held: the search box's selection.
pub fn dragged(host: &dyn ClientHost, screen: &ScreenView<'_>, button: i32) -> bool {
    if !screen_shown(host, screen) {
        return false;
    }
    with(|s| {
        if s.search_focused() {
            s.search.mouse_dragged(host, screen.mouse, button);
        }
        s.pressed.get(button.clamp(0, 7) as usize).copied().unwrap_or(false)
    })
    .unwrap_or(false)
}

/// The wheel (`screen_mouse_scrolled_pre`): turns the page of the overlay under
/// the pointer.
pub fn scrolled(host: &dyn ClientHost, screen: &ScreenView<'_>, scroll: [f64; 2]) -> bool {
    if !screen_shown(host, screen) {
        return false;
    }
    let p = (screen.mouse[0], screen.mouse[1]);
    let delta = if scroll[1] > 0.0 {
        -1
    } else if scroll[1] < 0.0 {
        1
    } else {
        return false;
    };
    with(|s| {
        if !s.shown {
            return false;
        }
        let hit = hit_at(s, p);
        if s.recipes.is_open() {
            match hit {
                Some(Hit::Tab(_) | Hit::TabPage(_)) => s.recipes.turn_tab(delta),
                _ => {
                    let per = s.per_page.max(1);
                    s.recipes.turn_page(delta, per);
                }
            }
            return true;
        }
        match hit {
            Some(Hit::List(_) | Hit::ListPage(_) | Hit::Search | Hit::Config) => {
                let len = s.filtered.as_ref().map_or(0, Vec::len);
                s.list_page = jei::turn(s.list_page, delta, jei::pages(len, s.list_per.max(1)));
                true
            }
            Some(Hit::Bookmark(_) | Hit::BookmarkPage(_)) => {
                let per = s.bookmark_per;
                let len = bookmarks(s).keys.len();
                s.bookmark_page = jei::turn(s.bookmark_page, delta, jei::pages(len, per.max(1)));
                true
            }
            Some(Hit::Area) => true,
            _ => false,
        }
    })
    .unwrap_or(false)
}

/// Whether the key (with its modifiers) is JEI's key `name` as the player bound it.
fn is_key(host: &dyn ClientHost, name: &str, key: &str, modifiers: u32) -> bool {
    let Some((bound, mods)) = host.mod_key(jei::ID, name) else { return false };
    // The modifiers held now too: a key event can come without them (a script's).
    let modifiers = modifiers | host.modifiers().bits;
    bound == key && (mods.bits == 0 || modifiers & mods.bits == mods.bits)
}

/// A key over a container screen (`screen_key_pressed_pre`): true when the mod
/// took it.
pub fn key_pressed(host: &dyn ClientHost, screen: &ScreenView<'_>, key: &str, modifiers: u32) -> bool {
    if !screen_shown(host, screen) {
        return false;
    }
    let shift = modifiers & SHIFT != 0;
    let p = (screen.mouse[0], screen.mouse[1]);
    let is = |name: &str| is_key(host, name, key, modifiers);
    let mut slot_key: Option<jei::Lookup> = None;
    let mut bookmark_slot = false;
    let taken = with(|s| {
        if !s.shown {
            return false;
        }
        // The search box takes every key but Escape and Enter, which let it go.
        if s.search_focused() {
            match key {
                "key.keyboard.escape" | "key.keyboard.enter" | "key.keyboard.keypad.enter" => s.unfocus_search(host),
                _ => {
                    s.search.key_pressed(host, key, modifiers);
                }
            }
            return true;
        }
        if is("toggle_overlay") {
            let shown = !settings(host, s).overlay;
            set_setting(host, s, "overlay", shown);
            return true;
        }
        if is("focus_search") {
            if settings(host, s).overlay {
                let id = s.search_id;
                s.search.set_focus(host, Some(id));
            }
            return true;
        }
        if is("toggle_bookmarks") {
            let shown = !settings(host, s).bookmarks;
            set_setting(host, s, "bookmarks", shown);
            return true;
        }
        if is("toggle_cheat") {
            let cheat = !settings(host, s).cheat;
            set_setting(host, s, "cheat", cheat);
            return true;
        }
        let hit = hit_at(s, p);
        let over = match hit {
            Some(Hit::List(id) | Hit::Bookmark(id) | Hit::Slot(id) | Hit::Catalyst(id)) => Some(id),
            _ => None,
        };
        let covered = s.recipes.is_open();
        let which = if is("show_recipe") {
            Some(0)
        } else if is("show_uses") {
            Some(1)
        } else if is("bookmark") {
            Some(2)
        } else {
            None
        };
        if let Some(k) = which {
            match over {
                Some(id) => match k {
                    0 => open(host, s, Lookup::Recipes(id)),
                    1 => open(host, s, Lookup::Uses(id)),
                    _ => toggle_bookmark(host, s, id),
                },
                // A slot of the screen's: looked up below, and the key's own use
                // (a game text box's letter) goes on.
                None if !covered && hit.is_none() => {
                    match k {
                        0 => slot_key = Some(Lookup::Recipes(0)),
                        1 => slot_key = Some(Lookup::Uses(0)),
                        _ => bookmark_slot = true,
                    }
                    return false;
                }
                None => {}
            }
            return true;
        }
        if covered {
            let inventory = is_inventory_key(host, key);
            if key == "key.keyboard.escape" || inventory {
                s.recipes.close();
            } else if is("recipe_back") {
                if let Some(data) = s.data.as_ref()
                    && !s.recipes.back(&data.index)
                {
                    s.recipes.close();
                }
            } else if is("previous_page") || is("next_page") {
                let d = if is("previous_page") { -1 } else { 1 };
                if shift {
                    s.recipes.turn_tab(d);
                } else {
                    let per = s.per_page.max(1);
                    s.recipes.turn_page(d, per);
                }
            }
            // Nothing under the recipes screen hears a key.
            return true;
        }
        if is("previous_page") || is("next_page") {
            let d = if is("previous_page") { -1 } else { 1 };
            let len = s.filtered.as_ref().map_or(0, Vec::len);
            s.list_page = jei::turn(s.list_page, d, jei::pages(len, s.list_per.max(1)));
            return true;
        }
        false
    })
    .unwrap_or(false);
    // R, U or A over a slot of the screen: its stack, components and all.
    if (slot_key.is_some() || bookmark_slot)
        && let Some(stack) = hovered_stack(host, p)
    {
        with(|s| {
            let Some(id) = s.data.as_ref().and_then(|d| d.id_of(host, &stack)) else { return };
            match slot_key {
                Some(Lookup::Recipes(_)) => open(host, s, Lookup::Recipes(id)),
                Some(Lookup::Uses(_)) => open(host, s, Lookup::Uses(id)),
                _ => toggle_bookmark(host, s, id),
            }
        });
    }
    taken
}

/// A character typed (`screen_char_typed_pre`): the search box's, when it has focus.
pub fn char_typed(host: &dyn ClientHost, screen: &ScreenView<'_>, c: char) -> bool {
    if !screen_shown(host, screen) {
        return false;
    }
    with(|s| {
        if s.search_focused() {
            s.search.char_typed(host, c);
            return true;
        }
        s.recipes.is_open()
    })
    .unwrap_or(false)
}

/// The container screen closed.
pub fn closed(host: &dyn ClientHost) {
    with(|s| {
        s.recipes.close();
        s.unfocus_search(host);
        s.shown = false;
        s.tip = None;
    });
}

/// The game's tooltips stay hidden under the recipes screen. JEI draws its own
/// with the state in hand, so this asks nothing then and lets it show.
pub fn hide_tooltip() -> bool {
    with(|s| s.shown && s.recipes.is_open()).unwrap_or(false)
}
