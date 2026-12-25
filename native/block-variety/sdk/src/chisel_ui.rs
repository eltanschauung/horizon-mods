//! What the chisel's menu (`chisel_menu`) says between client and server, and the names its search
//! goes by.
//!
//! The server says what is in the chisel's slot (`HELD`: "id\ncount", count 0 for nothing); the
//! client says what to make of it (`CHOOSE`: "target\nwhole", "target\none" or "target\nall").

use std::sync::Mutex;

use crate::names::NAMES;

pub const CHOOSE: &str = "block_variety_native:chisel";
pub const HELD: &str = "block_variety_native:chisel_held";

/// How much a click turns: the slot's stack, one of it, or it and every stack of the block in the
/// player's inventory.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum How {
    Whole,
    One,
    All,
}

pub fn encode_open(held: &str, count: u32) -> Vec<u8> {
    format!("{held}\n{count}").into_bytes()
}

pub fn decode_open(data: &[u8]) -> Option<(String, u32)> {
    let s = std::str::from_utf8(data).ok()?;
    let (held, count) = s.split_once('\n')?;
    Some((held.to_owned(), count.parse().ok()?))
}

pub fn encode_choose(target: &str, how: How) -> Vec<u8> {
    let how = match how {
        How::Whole => "whole",
        How::One => "one",
        How::All => "all",
    };
    format!("{target}\n{how}").into_bytes()
}

pub fn decode_choose(data: &[u8]) -> Option<(String, How)> {
    let s = std::str::from_utf8(data).ok()?;
    let (target, how) = s.split_once('\n')?;
    let how = match how {
        "whole" => How::Whole,
        "one" => How::One,
        "all" => How::All,
        _ => return None,
    };
    Some((target.to_owned(), how))
}

/// What a block is called, as its item is in English (its id when it isn't known).
pub fn name(id: &str) -> &str {
    match NAMES.binary_search_by(|(i, _)| (*i).cmp(id)) {
        Ok(k) => NAMES[k].1,
        Err(_) => id,
    }
}

/// The entries the search lets through.
pub fn shown(entries: &[&'static str], filter: &str) -> Vec<&'static str> {
    if filter.is_empty() {
        return entries.to_vec();
    }
    let f = filter.to_lowercase();
    entries.iter().copied().filter(|b| name(b).to_lowercase().contains(&f) || b.contains(&f)).collect()
}

/// What the input hooks (which can't send) leave for the client tick.
pub static OUTBOX: Mutex<Vec<(&'static str, Vec<u8>)>> = Mutex::new(Vec::new());

pub fn send(channel: &'static str, data: Vec<u8>) {
    if let Ok(mut out) = OUTBOX.lock() {
        out.push((channel, data));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_are_sorted_and_found() {
        assert!(NAMES.windows(2).all(|w| w[0].0 < w[1].0), "NAMES must be sorted by id for the search");
        assert_eq!(name("minecraft:crying_obsidian"), "Crying Obsidian");
        assert_ne!(name("block_variety:obsidian_1"), "block_variety:obsidian_1");
        assert_eq!(name("nope:nothing"), "nope:nothing");
    }

    #[test]
    fn messages_go_both_ways() {
        assert_eq!(decode_open(&encode_open("minecraft:stone", 64)), Some(("minecraft:stone".into(), 64)));
        assert_eq!(decode_open(&encode_open("", 0)), Some((String::new(), 0)));
        for how in [How::Whole, How::One, How::All] {
            assert_eq!(decode_choose(&encode_choose("block_variety:stone_3", how)), Some(("block_variety:stone_3".into(), how)));
        }
        assert_eq!(decode_choose(b"x\nmany"), None);
        assert_eq!(decode_open(b"x"), None);
    }

    #[test]
    fn the_search_finds_by_name_or_id() {
        let entries = crate::entries(crate::group_of("minecraft:stone").unwrap());
        let list = shown(&entries, "sm");
        assert!(!list.is_empty() && list.len() < entries.len());
        assert!(list.iter().all(|b| name(b).to_lowercase().contains("sm") || b.contains("sm")));
    }
}
