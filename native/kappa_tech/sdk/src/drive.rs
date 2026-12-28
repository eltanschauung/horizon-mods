//! Kappa Drives: item storage that is never set down. A drive keeps what it holds on its own
//! stack (`custom_data.drive`: each kind once, with how many), so it goes where it is carried
//! and loses nothing. It works only on a Kappa Server's shelves, in racks of drives alone
//! (`server.rs`), where the Kappa Terminal's network reaches them as one store.

use std::collections::BTreeMap;

use std::sync::Mutex;

use mod_api::{Compound, Host, HostTransaction, ItemPlace, ItemResource, ItemStack, ServerHost, Tag};

/// A drive: its item, name, how many items and kinds it holds, the letter a rack's look gives it
/// and the sprites drawn on the shelves: its face and its sides.
pub struct Drive {
    pub item: &'static str,
    pub name: &'static str,
    pub items: u64,
    pub kinds: usize,
    pub letter: char,
    pub face: &'static str,
    pub side: &'static str,
}

pub const DRIVES: [Drive; 3] = [
    Drive {
        item: "kappa_tech:kappa_drive",
        name: "Kappa Drive",
        items: 2_500,
        kinds: 32,
        letter: 'd',
        face: "kappa_tech:item/kappa_drive",
        side: "kappa_tech:item/kappa_drive_side",
    },
    Drive {
        item: "kappa_tech:upgraded_kappa_drive",
        name: "Upgraded Kappa Drive",
        items: 10_000,
        kinds: 48,
        letter: 'r',
        face: "kappa_tech:item/upgraded_kappa_drive",
        side: "kappa_tech:item/upgraded_kappa_drive_side",
    },
    Drive {
        item: "kappa_tech:giga_kappa_drive",
        name: "Giga Kappa Drive",
        items: 40_000,
        kinds: 64,
        letter: 'o',
        face: "kappa_tech:item/giga_kappa_drive",
        side: "kappa_tech:item/giga_kappa_drive_side",
    },
];

pub fn drive(item: &str) -> Option<&'static Drive> {
    DRIVES.iter().find(|d| d.item == item)
}

pub fn of_letter(c: char) -> Option<&'static Drive> {
    DRIVES.iter().find(|d| d.letter == c)
}

/// Whether `item` may go in a drive: not a drive, a cell, or a box or bag of other items.
pub fn storable(item: &str) -> bool {
    drive(item).is_none()
        && crate::cell::tier(item).is_none()
        && !item.ends_with("shulker_box")
        && !item.starts_with("horizon_backpacks:")
        && !item.ends_with("bundle")
}

const KEY: &str = "drive";

fn key<K: From<&'static str>>(_: &BTreeMap<K, Tag>, k: &'static str) -> K {
    k.into()
}

fn custom_data(stack: &ItemStack) -> Compound {
    stack
        .components()
        .and_then(|c| {
            let n = c.as_nbt();
            match n.get(&key(&n, "minecraft:custom_data")).cloned() {
                Some(Tag::Compound(data)) => Some(data),
                _ => None,
            }
        })
        .unwrap_or_default()
}

/// What a drive stack holds: each kind (a stack of one) with how many.
pub fn contents(host: &dyn Host, stack: &ItemStack) -> Vec<(ItemStack, u64)> {
    let data = custom_data(stack);
    let Some(Tag::List(list)) = data.get(&key(&data, KEY)) else { return Vec::new() };
    list.iter()
        .filter_map(|t| {
            let Tag::Compound(c) = t else { return None };
            let Some(Tag::Compound(item)) = c.get(&key(c, "item")) else { return None };
            let n = match c.get(&key(c, "count")) {
                Some(Tag::Long(n)) => *n,
                Some(Tag::Int(n)) => i64::from(*n),
                _ => 0,
            };
            let s = ItemStack::from_nbt(host, item)?;
            (n > 0).then_some((s, n as u64))
        })
        .collect()
}

/// `stack` holding `list`, all else of it kept.
pub fn with_contents(host: &dyn Host, mut stack: ItemStack, list: &[(ItemStack, u64)]) -> Option<ItemStack> {
    let mut data = custom_data(&stack);
    let mut tags = Vec::with_capacity(list.len());
    for (item, n) in list {
        if *n == 0 {
            continue;
        }
        let mut one = item.to_nbt(host)?;
        one.insert("count".into(), Tag::Int(1));
        let mut c = Compound::new();
        c.insert("item".into(), Tag::Compound(one));
        c.insert("count".into(), Tag::Long(*n as i64));
        tags.push(Tag::Compound(c));
    }
    if tags.is_empty() {
        data.remove(&key(&data, KEY));
    } else {
        data.insert(KEY.into(), Tag::List(tags));
    }
    let mut patch = Compound::new();
    patch.insert("minecraft:custom_data".into(), Tag::Compound(data));
    stack.apply_components(&patch).ok()?;
    Some(stack)
}

/// Drives crafted from a drive that held something: the crafter, the new drive's item, the old one.
static CRAFTED: Mutex<Vec<(u128, String, ItemStack)>> = Mutex::new(Vec::new());

/// A bigger drive was crafted round a smaller one: what that held goes into the new one, on this
/// tick's end (the craft itself can't be changed from here).
pub fn crafted(host: &dyn Host, event: &mod_api::ItemCraftedEvent<'_>) {
    let made = event.stack.item().id(host);
    if drive(&made).is_none() {
        return;
    }
    for old in event.inputs.iter().flatten() {
        if drive(&old.item().id(host)).is_some()
            && !contents(host, old).is_empty()
            && let Ok(mut c) = CRAFTED.lock()
        {
            c.push((event.player, made.clone(), old.clone()));
        }
    }
}

/// Fills the drives just crafted. One that is nowhere on its crafter leaves them the old drive.
pub fn tick(host: &mut dyn ServerHost) {
    let made = CRAFTED.lock().map(|mut c| std::mem::take(&mut *c)).unwrap_or_default();
    for (player, item, old) in made {
        let Some(p) = host.player(player) else { continue };
        let list = contents(&*host, &old);
        let cursor = p.container_menu(&*host).map(|menu| ItemPlace::PlayerCursor { menu });
        let places = cursor.into_iter().chain((0..36).map(|slot| ItemPlace::PlayerSlot { player, slot }));
        let mut done = false;
        for place in places {
            let Some(now) = place.stack(host) else { continue };
            if now.item().id(&*host) != item || !contents(&*host, &now).is_empty() {
                continue;
            }
            let Some(full) = with_contents(&*host, now.clone(), &list) else { break };
            done = host
                .transaction(|host, tx| {
                    let took = place.extract(host, tx, &ItemResource::of(&now), 1);
                    let put = place.insert(host, tx, &ItemResource::of(&full), 1);
                    if took == 1 && put == 1 { Ok(()) } else { Err(()) }
                })
                .is_ok();
            break;
        }
        if !done
            && let Some(level) = p.level(&*host)
            && let Some(at) = p.entity().position(&*host)
        {
            crate::drop_stack(host, level, at.map(|v| v.floor() as i32), old);
        }
    }
}

/// How many items `list` holds.
pub fn total<T>(list: &[(T, u64)]) -> u64 {
    list.iter().map(|e| e.1).sum()
}

/// Puts up to `amount` into `list`, beside the kind `same` finds or as a new kind `make` gives,
/// within `cap` items and `kinds` kinds: how many went in.
pub fn add<T>(list: &mut Vec<(T, u64)>, same: impl Fn(&T) -> bool, make: impl FnOnce() -> T, amount: u64, cap: u64, kinds: usize) -> u64 {
    let n = amount.min(cap.saturating_sub(total(list)));
    if n == 0 {
        return 0;
    }
    if let Some(e) = list.iter_mut().find(|e| same(&e.0)) {
        e.1 += n;
        return n;
    }
    if list.len() >= kinds {
        return 0;
    }
    list.push((make(), n));
    n
}

/// Takes up to `amount` of the kind `same` finds out of `list`: how many came out.
pub fn remove<T>(list: &mut Vec<(T, u64)>, same: impl Fn(&T) -> bool, amount: u64) -> u64 {
    let Some(i) = list.iter().position(|e| same(&e.0)) else { return 0 };
    let n = amount.min(list[i].1);
    list[i].1 -= n;
    if list[i].1 == 0 {
        list.remove(i);
    }
    n
}

/// A drive stack's tooltip.
pub fn item_lines(d: &Drive, stored: u64, kinds: usize) -> Vec<String> {
    let n = grouped;
    vec![
        format!("§7Stored: {} / {} items", n(stored), n(d.items)),
        format!("§7Kinds: {kinds} / {}", d.kinds),
        "§8Goes on a Kappa Server's shelves, in racks of drives alone".to_owned(),
        "§8The Kappa Terminal's network reaches them as one store".to_owned(),
    ]
}

/// Where the drive in `slot` stands, facing north: its west, bottom and north corner, in pixels.
/// Its face out, in three even stacks a shelf: five a shelf from the top one down, the fifth rack's
/// ten more on top, from the viewer's left.
pub fn lie(slot: usize) -> [f32; 3] {
    let (shelf, i) = if slot < crate::server::SLOTS {
        (slot / 5, slot % 5)
    } else {
        let n = slot - crate::server::SLOTS;
        (n % 4, 5 + n / 4)
    };
    let (stack, level) = (i % 3, i / 3);
    const X: [f32; 3] = [10.0, 6.1, 2.2];
    [X[stack], crate::server::SHELVES[3 - shelf] + level as f32 * HIGH, 4.0]
}

/// A drive on the shelves: its face as wide and high as the texture's strip (16 by 9), scaled down
/// to a button's size; it goes back as deep as a drive bay.
pub const WIDE: f32 = 3.8;
pub const HIGH: f32 = WIDE * 9.0 / 16.0;
pub const DEEP: f32 = 8.0;

/// `n` with its thousands marked: `2,500`.
pub fn grouped(n: u64) -> String {
    let s = n.to_string();
    let mut out = String::new();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(c);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn adds_within_items_and_kinds() {
        let mut list: Vec<(u8, u64)> = Vec::new();
        assert_eq!(add(&mut list, |k| *k == 1, || 1, 2_000, 2_500, 2), 2_000);
        assert_eq!(add(&mut list, |k| *k == 2, || 2, 2_000, 2_500, 2), 500);
        assert_eq!(add(&mut list, |k| *k == 3, || 3, 1, 2_500, 2), 0);
        assert_eq!(total(&list), 2_500);
        assert_eq!(remove(&mut list, |k| *k == 2, 900), 500);
        assert_eq!(list.len(), 1);
        assert_eq!(add(&mut list, |k| *k == 3, || 3, 10, 2_500, 2), 10);
    }

    #[test]
    fn tiers_hold_more() {
        assert_eq!(DRIVES[0].items, 2_500);
        assert!(DRIVES.windows(2).all(|w| w[1].items > w[0].items && w[1].kinds >= w[0].kinds));
        assert!(DRIVES.iter().all(|d| of_letter(d.letter).is_some_and(|e| e.item == d.item)));
    }

    #[test]
    fn piles_stay_even_and_inside() {
        use crate::server::{BONUS, SLOTS, SHELVES};
        let mut seen = std::collections::HashSet::new();
        for slot in 0..SLOTS + BONUS {
            let [x, y, z] = lie(slot);
            assert!(x >= 2.0 && x + WIDE <= 14.0 && z >= 3.0 && z + DEEP <= 14.0);
            // Under the shelf above (shelves are 11 apart, 1 thick).
            let shelf = SHELVES.iter().rev().position(|&s| (s..s + 11.0).contains(&y)).unwrap();
            assert!(y + HIGH <= SHELVES[3 - shelf] + 10.0);
            assert!(seen.insert(((x * 4.0) as i32, (y * 4.0) as i32)));
        }
        // A shelf's stacks differ by at most one.
        for shelf in 0..4 {
            let on = |s: usize| SHELVES.iter().rev().position(|&t| (t..t + 11.0).contains(&lie(s)[1])) == Some(shelf);
            let n = |x: f32| (0..SLOTS + BONUS).filter(|&s| lie(s)[0] == x && on(s)).count();
            let counts = [n(10.0), n(6.1), n(2.2)];
            assert!(counts.iter().max().unwrap() - counts.iter().min().unwrap() <= 1, "{counts:?}");
        }
        assert_eq!(grouped(2_500), "2,500");
        assert_eq!(grouped(40_000), "40,000");
        assert_eq!(grouped(999), "999");
        assert!(storable("minecraft:cobblestone"));
        assert!(!storable("kappa_tech:kappa_drive") && !storable("minecraft:red_shulker_box") && !storable("kappa_tech:kappa_cell"));
    }
}
