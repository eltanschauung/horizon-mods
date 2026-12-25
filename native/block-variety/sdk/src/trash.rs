//! Trash Cans' Item Trash Can (by SuperMartijn642), as that mod has it: one slot that everything
//! goes into (a hopper, a pipe, a shift-click from the inventory) and a row of nine filter cells
//! above it, with a switch between a whitelist and a blacklist. What goes in and passes the filter
//! is gone the next tick.
//!
//! The filter cells hold no items: click one with an item to set it (nothing is used up), with an
//! empty hand to clear it. On a whitelist, only what is in the filter is binned; on a blacklist
//! (the default: an empty blacklist bins everything), all but it. Anything the filter keeps out
//! stays in the slot until it is taken back out.
//!
//! The filter is saved in the can (`filter`: the item ids, one a line; `whitelist`). Its menu shows
//! it through the data slots: each cell's item as its place in the item registry plus one (0 for
//! none), then the switch. Both sides list items in the same order.
use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};

use mod_api::*;

pub const BLOCK: &str = "block_variety:item_trash_can";
pub const ENTITY: &str = "block_variety_native:item_trash_can";
/// The menu (`data/block_variety_native/horizon/menu/item_trash_can.json`).
pub const MENU: &str = "block_variety_native:item_trash_can";
pub const CELLS: usize = 9;
const FILTER: &str = "filter";
const WHITELIST: &str = "whitelist";

// Where things are on its screen, from the panel's corner.
const CELL_Y: f32 = 20.0;
const SLOT_AT: [f32; 2] = [80.0, 50.0];
const SWITCH: [f32; 4] = [8.0, 50.0, 62.0, 18.0];

fn cell_at(i: usize) -> [f32; 4] {
    [8.0 + 18.0 * i as f32, CELL_Y, 18.0, 18.0]
}

fn over(at: [f32; 2], r: [f32; 4]) -> bool {
    at[0] >= r[0] && at[0] < r[0] + r[2] && at[1] >= r[1] && at[1] < r[1] + r[3]
}

/// One slot that every face fills and none takes from.
pub fn container(block: &str) -> Option<ModContainer> {
    if block != BLOCK {
        return None;
    }
    Some(ModContainer { facing: None,
        slots: 1,
        faces: std::array::from_fn(|_| vec![0]),
        inputs: vec![0],
        outputs: Vec::new(),
        menu: Some(MENU.to_owned()),
    })
}

pub fn ticks(block: &str) -> bool {
    block == BLOCK
}

// ---- The filter ----

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Filter {
    pub cells: [Option<String>; CELLS],
    pub whitelist: bool,
}

impl Filter {
    pub fn read(nbt: &Compound) -> Self {
        let mut f = Filter::default();
        if let Some(Tag::String(s)) = nbt.get(&FILTER.into())
            && let Ok(s) = s.to_string()
        {
            for (cell, id) in f.cells.iter_mut().zip(s.split('\n')) {
                *cell = (!id.is_empty()).then(|| id.to_owned());
            }
        }
        f.whitelist = matches!(nbt.get(&WHITELIST.into()), Some(Tag::Byte(1)));
        f
    }

    pub fn write(&self, nbt: &mut Compound) {
        let ids: Vec<&str> = self.cells.iter().map(|c| c.as_deref().unwrap_or("")).collect();
        nbt.insert(FILTER.into(), Tag::String(ids.join("\n").as_str().into()));
        nbt.insert(WHITELIST.into(), Tag::Byte(i8::from(self.whitelist)));
    }

    /// Whether the can bins `item`.
    pub fn bins(&self, item: &str) -> bool {
        let listed = self.cells.iter().any(|c| c.as_deref() == Some(item));
        listed == self.whitelist
    }
}

/// What a click in the menu asked for, kept for the can's own tick.
#[derive(Clone, Debug, PartialEq)]
enum Act {
    Switch,
    Set(usize, Option<String>),
}

static ACTS: Mutex<Vec<([i32; 3], Act)>> = Mutex::new(Vec::new());

/// Each item's place in the registry, by id (the server's side of the data slots).
static INDEX: OnceLock<HashMap<String, i32>> = OnceLock::new();

fn index_of(host: &dyn Host, item: &str) -> i32 {
    if INDEX.get().is_none() {
        let keys = host.item_keys();
        if keys.is_empty() {
            return 0;
        }
        let _ = INDEX.set(keys.iter().enumerate().map(|(i, k)| (k.id(host), i as i32 + 1)).collect());
    }
    INDEX.get().and_then(|m| m.get(item).copied()).unwrap_or(0)
}

fn data_of(host: &dyn Host, f: &Filter) -> Vec<i32> {
    let mut data: Vec<i32> = f.cells.iter().map(|c| c.as_deref().map_or(0, |id| index_of(host, id))).collect();
    data.push(i32::from(f.whitelist));
    data
}

/// Takes the menu's clicks, bins what passes the filter, and keeps the menu's view up to date.
pub fn tick(host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent<'_>) {
    if event.entity.id() != ENTITY {
        *event.reply = BlockEntityTickReply::Unchanged;
        return;
    }
    let before = Filter::read(&event.entity.nbt);
    let mut f = before.clone();
    if let Ok(mut acts) = ACTS.lock() {
        acts.retain(|(pos, act)| {
            if *pos != event.pos {
                return true;
            }
            match act {
                Act::Switch => f.whitelist = !f.whitelist,
                Act::Set(i, item) => f.cells[*i] = item.clone(),
            }
            false
        });
    }
    let binned = event.entity.items.first().cloned().flatten().is_some_and(|s| f.bins(&s.item().id(&*host)));
    let data = data_of(&*host, &f);
    if f == before && !binned && event.entity.data == data {
        *event.reply = BlockEntityTickReply::Unchanged;
        return;
    }
    if f != before {
        f.write(&mut event.entity.nbt);
    }
    if binned {
        event.entity.items[0] = None;
    }
    event.entity.data = data;
}

/// A click on the switch or a filter cell (the client sends which, `screen_click`).
pub fn menu_button(host: &mut dyn ServerHost, event: &mut MenuButtonEvent<'_>) {
    if event.entity.id() != ENTITY {
        return;
    }
    let act = match event.context.id {
        0 => Act::Switch,
        n @ 1..=9 => Act::Set(n as usize - 1, event.carried.as_ref().map(|s| s.item().id(&*host))),
        _ => return,
    };
    if let Ok(mut acts) = ACTS.lock()
        && acts.len() < 256
    {
        acts.push((event.context.pos, act));
    }
}

// ---- Its screen ----

pub fn screen(block: &str) -> Option<Screen> {
    (block == BLOCK).then(|| Screen {
        width: 176.0,
        height: 166.0,
        armor_x: 0., armor_y: 0., offhand_x: 0., offhand_y: 0.,
        slots: vec![Some(mod_api::ScreenSlot { no_item_icon: None, position: SLOT_AT })],
        inventory_y: 84.0,
        inventory_x: 8.0,
        own_labels: false,
        own_background: false,
        recipe_book: None,
        recipe_book_toggle: None,
    })
}

/// Which button a click is: 0 the switch, 1 to 9 a filter cell. The click goes no further.
pub fn click(block: &str, at: [f32; 2]) -> Option<i32> {
    if block != BLOCK {
        return None;
    }
    if over(at, SWITCH) {
        return Some(0);
    }
    (0..CELLS).find(|&i| over(at, cell_at(i))).map(|i| i as i32 + 1)
}

/// The items in registry order, on the client (the other side of the data slots).
static KEYS: OnceLock<Vec<ItemKey>> = OnceLock::new();

fn key_at(host: &dyn ClientHost, index: i32) -> Option<ItemKey> {
    if KEYS.get().is_none() {
        let keys = host.item_keys();
        if keys.is_empty() {
            return None;
        }
        let _ = KEYS.set(keys);
    }
    KEYS.get()?.get(usize::try_from(index).ok()?.checked_sub(1)?).copied()
}

pub fn draw(host: &dyn ClientHost, block: &str, data: &[i32], d: &mut dyn DrawContext, origin: [f32; 2]) {
    if block != BLOCK {
        return;
    }
    let at = |x: f32, y: f32| [origin[0] + x, origin[1] + y];
    for i in 0..CELLS {
        let r = cell_at(i);
        let [x, y] = at(r[0], r[1]);
        // A vanilla slot's frame, a little darker: a filter cell, not a slot.
        d.fill([x, y, 18.0, 18.0], 0xFF_37_37_37);
        d.fill([x + 1.0, y + 1.0, 17.0, 17.0], 0xFF_FF_FF_FF);
        d.fill([x + 1.0, y + 1.0, 16.0, 16.0], 0xFF_6E_6E_6E);
        if let Some(key) = data.get(i).and_then(|&n| key_at(host, n)) {
            d.item(key, [x + 1.0, y + 1.0], 16.0);
        }
    }
    let whitelist = data.get(CELLS) == Some(&1);
    let [x, y] = at(SWITCH[0], SWITCH[1]);
    d.fill([x, y, SWITCH[2], SWITCH[3]], 0xFF_00_00_00);
    d.fill([x + 1.0, y + 1.0, SWITCH[2] - 2.0, SWITCH[3] - 2.0], if whitelist { 0xFF_3C_6E_3C } else { 0xFF_6E_3C_3C });
    let label = if whitelist { "Whitelist" } else { "Blacklist" };
    let w = d.text_width(label);
    d.text(label, [x + (SWITCH[2] - w) / 2.0, y + 5.0], 0xFF_FF_FF_FF, true);
    let hint = if whitelist { "Bins these" } else { "Spares these" };
    d.text(hint, at(100.0, 55.0), 0xFF_40_40_40, false);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_can_has_one_slot_every_face_fills() {
        let c = container(BLOCK).unwrap();
        assert_eq!(c.slots, 1);
        assert_eq!(c.inputs, vec![0]);
        assert!(c.outputs.is_empty());
        assert!(c.faces.iter().all(|f| *f == vec![0]));
        assert!(container("block_variety:frame_chest").is_none());
        assert!(ticks(BLOCK));
    }

    #[test]
    fn the_filter_bins_by_its_list() {
        let mut f = Filter::default();
        assert!(f.bins("minecraft:dirt"), "an empty blacklist bins everything");
        f.cells[3] = Some("minecraft:diamond".into());
        assert!(!f.bins("minecraft:diamond") && f.bins("minecraft:dirt"));
        f.whitelist = true;
        assert!(f.bins("minecraft:diamond") && !f.bins("minecraft:dirt"));
        let mut nbt = Compound::default();
        f.write(&mut nbt);
        assert_eq!(Filter::read(&nbt), f);
        assert_eq!(Filter::read(&Compound::default()), Filter::default());
    }

    #[test]
    fn clicks_find_the_switch_and_the_cells() {
        assert_eq!(click(BLOCK, [10.0, 55.0]), Some(0));
        assert_eq!(click(BLOCK, [9.0, 21.0]), Some(1));
        assert_eq!(click(BLOCK, [8.0 + 18.0 * 8.0 + 1.0, 30.0]), Some(9));
        assert_eq!(click(BLOCK, [SLOT_AT[0] + 2.0, SLOT_AT[1] + 2.0]), None, "the slot is the menu's");
        assert_eq!(click("block_variety:frame_chest", [10.0, 55.0]), None);
    }
}
