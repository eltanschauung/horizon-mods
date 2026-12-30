//! Getting blocks into the chisel's slot. The game itself answers only plain and shift clicks on a
//! slot a mod backs, and its shift-click does nothing while the slot holds another block. Here a
//! shift-click on a stack of the inventory always puts it in, what was in the slot taking its
//! place, and a drag, a number key and a gathering double click on the menu work too.

use mod_api::{HostTransaction, ItemPlace, ItemResource, ItemStack, MenuClickedEvent, PlayerRef, ServerHost, Text};

use crate::chisel_menu::{has_own, inside, KEEPS};
use crate::chisel_ui::name;

/// The client shift-clicked an inventory slot of the menu: "slot", as the inventory counts them.
pub const PUT: &str = "block_variety_native:chisel_put";

/// The inventory slot under `mouse` in a menu panel at `rect` whose inventory starts at (8, 140).
pub fn inventory_slot(rect: [f32; 4], mouse: [f32; 2]) -> Option<i32> {
    let (x, y) = (mouse[0] - rect[0] - 7.0, mouse[1] - rect[1] - 139.0);
    if !(0.0..162.0).contains(&x) {
        return None;
    }
    let col = (x / 18.0) as i32;
    if (0.0..54.0).contains(&y) {
        Some(9 + (y / 18.0) as i32 * 9 + col)
    } else {
        (58.0..76.0).contains(&y).then_some(col)
    }
}

pub fn decode(data: &[u8]) -> Option<i32> {
    std::str::from_utf8(data).ok()?.parse().ok().filter(|s| (0..36).contains(s))
}

/// What a click the game does not answer means here.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Does {
    /// The hand's stack into the slot: all of it, or one.
    Hand { all: bool },
    /// The slot and an inventory slot change places.
    Key(i32),
    /// The hand's stack filled up from the inventory.
    Gather,
}

fn does(slot: i32, button: i32, mode: i32) -> Option<Does> {
    match (mode, slot, button) {
        // A drag tells its slots one by one: header 1, the button above it.
        (5, 0, 1 | 5) => Some(Does::Hand { all: button == 1 }),
        (2, 0, 0..=8 | 40) => Some(Does::Key(button)),
        (6, 0.., 0) => Some(Does::Gather),
        _ => None,
    }
}

/// `stack` as it goes in: without leftover data, unless that is a name or things in it.
fn clean(stack: &ItemStack) -> ItemResource {
    if KEEPS.iter().any(|k| has_own(stack, k)) { ItemResource::of(stack) } else { ItemResource::of(&ItemStack::of(stack.item())) }
}

/// Puts up to `want` of what is at `from` in the chisel's slot. Another block there goes to `from`,
/// when all of `from` goes in. Whether anything moved; Err says why nothing could.
fn put(host: &mut dyn ServerHost, player: PlayerRef, from: &ItemPlace, want: u32) -> Result<bool, String> {
    let Some(stack) = from.stack(host) else { return Ok(false) };
    let id = stack.item().id(host);
    if crate::group_of(&id).is_none() {
        return Err(format!("it has nothing to make of {}", name(&id)));
    }
    let Some(h) = inside(host, player.uuid()) else { return Ok(false) };
    let (raw, new) = (ItemResource::of(&stack), clean(&stack));
    let have = stack.count();
    let want = want.min(have);
    let old = h.resource(host, 0).map(|r| (r, h.amount(host, 0))).filter(|(_, n)| *n > 0);
    host.transaction(|host, tx| -> Result<bool, String> {
        let mut back = None;
        let mut take = want;
        if let Some((held, n)) = old {
            if held == new {
                // The same block: as much as there is room for.
                take = h.insert(host, tx, 0, &new, want);
                if take > 0 && from.extract(host, tx, &raw, take) != take {
                    return Err("the stack would not leave its place".into());
                }
                return Ok(take > 0);
            }
            if want < have {
                return Err("another block is in the slot".into());
            }
            if h.extract(host, tx, 0, &held, n) != n {
                return Err(format!("{} would not leave the slot", name(&held.item().id(host))));
            }
            back = Some((held, n));
        }
        if from.extract(host, tx, &raw, take) != take {
            return Err("the stack would not leave its place".into());
        }
        let went = h.insert(host, tx, 0, &new, take);
        if went != take {
            return Err(format!("only {went} of {take} {} went in", name(&id)));
        }
        if let Some((held, n)) = back
            && from.insert(host, tx, &held, n) != n
        {
            return Err("there was no room for what was in the slot".into());
        }
        Ok(true)
    })
}

/// What is in the slot into the empty inventory slot `to`.
fn take_out(host: &mut dyn ServerHost, player: PlayerRef, to: &ItemPlace) -> Result<bool, String> {
    let Some(h) = inside(host, player.uuid()) else { return Ok(false) };
    let Some(held) = h.resource(host, 0) else { return Ok(false) };
    let n = h.amount(host, 0);
    if n == 0 {
        return Ok(false);
    }
    host.transaction(|host, tx| {
        let moved = h.extract(host, tx, 0, &held, n) == n && to.insert(host, tx, &held, n) == n;
        if moved { Ok(true) } else { Err("the slot would not give its blocks".to_owned()) }
    })
}

fn gather(host: &mut dyn ServerHost, player: PlayerRef, hand: &ItemPlace) -> Result<bool, String> {
    let Some(resource) = hand.resource(host) else { return Ok(false) };
    let mut any = false;
    for slot in 0..36 {
        let from = ItemPlace::PlayerSlot { player: player.uuid(), slot };
        let Some(stack) = from.stack(host).filter(|s| ItemResource::of(s) == resource) else { continue };
        let moved = host
            .transaction(|host, tx| {
                let n = hand.insert(host, tx, &resource, stack.count());
                if from.extract(host, tx, &resource, n) == n { Ok(n) } else { Err(()) }
            })
            .unwrap_or(0);
        any |= moved > 0;
        if moved < stack.count() {
            break;
        }
    }
    Ok(any)
}

fn locked(host: &dyn ServerHost, player: PlayerRef, slot: i32) -> bool {
    player.selected_slot(host).is_some_and(|s| s as i32 == slot)
}

fn said(host: &mut dyn ServerHost, player: PlayerRef, done: Result<bool, String>) -> bool {
    match done {
        Ok(moved) => moved,
        Err(why) => {
            let _ = player.tell(host, Text::literal(&format!("§cChisel: {why}")));
            false
        }
    }
}

/// The client's shift-click on inventory slot `slot`.
pub fn shift(host: &mut dyn ServerHost, player: PlayerRef, slot: i32) {
    // The chisel itself stays where it is.
    if locked(host, player, slot) || player.game_mode(host) == Some(mod_api::GameMode::Spectator) {
        return;
    }
    let done = put(host, player, &ItemPlace::PlayerSlot { player: player.uuid(), slot }, u32::MAX);
    if said(host, player, done) {
        crate::chisel_menu::watch(host, player);
    }
}

/// A click the game left to the mods in the chisel's menu: whether it was one of these.
pub fn clicked(host: &mut dyn ServerHost, event: &MenuClickedEvent) -> bool {
    let Some(what) = does(event.slot, event.button, event.mode) else { return false };
    if !crate::chisel_menu::is_window(event.uuid, event.window) {
        return false;
    }
    let (Some(player), Some(menu)) = (host.player(event.uuid), host.menu(event.uuid, event.window)) else { return false };
    if player.game_mode(host) == Some(mod_api::GameMode::Spectator) {
        return true;
    }
    let done = match what {
        Does::Hand { all } => put(host, player, &menu.cursor(), if all { u32::MAX } else { 1 }),
        Does::Key(slot) if locked(host, player, slot) => Ok(false),
        Does::Key(slot) => {
            let place = ItemPlace::PlayerSlot { player: player.uuid(), slot };
            if place.amount(host) == 0 { take_out(host, player, &place) } else { put(host, player, &place, u32::MAX) }
        }
        Does::Gather => gather(host, player, &menu.cursor()),
    };
    if said(host, player, done) {
        crate::chisel_menu::watch(host, player);
        crate::throw::show_again(host, player, event.window);
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_inventory_slot_under_the_mouse() {
        let rect = [100.0, 20.0, 176.0, 222.0];
        let s = crate::chisel_menu::screen(crate::chisel_menu::MENU).unwrap();
        let at = |x: f32, y: f32| inventory_slot(rect, [rect[0] + s.inventory_x + x, rect[1] + s.inventory_y + y]);
        assert_eq!(at(0.0, 0.0), Some(9));
        assert_eq!(at(8.0 * 18.0 + 15.0, 2.0 * 18.0 + 15.0), Some(35));
        assert_eq!(at(0.0, 58.0), Some(0));
        assert_eq!(at(8.0 * 18.0 + 15.0, 58.0 + 15.0), Some(8));
        // Between the rows and the hotbar, beside them, and on the chisel's own slot: none.
        assert_eq!(at(0.0, 55.0), None);
        assert_eq!(at(163.0, 0.0), None);
        assert_eq!(at(-3.0, 0.0), None);
        assert_eq!(at(0.0, -100.0), None);
    }

    #[test]
    fn only_clicks_the_game_leaves_are_answered() {
        assert_eq!(does(0, 1, 5), Some(Does::Hand { all: true }));
        assert_eq!(does(0, 5, 5), Some(Does::Hand { all: false }));
        assert_eq!(does(0, 3, 2), Some(Does::Key(3)));
        assert_eq!(does(0, 40, 2), Some(Does::Key(40)));
        assert_eq!(does(12, 0, 6), Some(Does::Gather));
        // A drag's start and end, one over the inventory, a throw, a plain and a shift click.
        for (slot, button, mode) in [(-999, 0, 5), (-999, 2, 5), (7, 1, 5), (0, 0, 4), (0, 0, 0), (3, 0, 1), (7, 3, 2)] {
            assert_eq!(does(slot, button, mode), None);
        }
    }

    #[test]
    fn only_inventory_slots_are_heard() {
        assert_eq!(decode(b"0"), Some(0));
        assert_eq!(decode(b"35"), Some(35));
        for bad in [&b"36"[..], b"-1", b"40", b"", b"x"] {
            assert_eq!(decode(bad), None);
        }
    }

    #[test]
    fn crafted_old_vents_have_a_group() {
        assert!(crate::group_of("block_variety:chisel_factory_plating").is_some());
    }
}
