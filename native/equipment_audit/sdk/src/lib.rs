// SPDX-License-Identifier: MIT
use mod_api::Hooks;
use std::{cell::RefCell, collections::HashMap};

#[derive(Default)]
struct Mod;
#[mod_api::horizon_mod]
impl Hooks for Mod {}

// Positions after the main inventory are the offhand and menu cursor.
// Keep session numbers only. Never log player identity, packet bodies or custom NBT.
type Spears = Vec<(usize, String, u32)>;
#[derive(Default)]
struct State {
    spears: Spears,
    last: Option<&'static str>,
}
thread_local! {
    static TRACK: RefCell<HashMap<u32, State>> = RefCell::new(HashMap::new());
}
pub fn retain_online(online: impl Fn(u32) -> bool) {
    TRACK.with_borrow_mut(|map| map.retain(|conn, _| online(*conn)));
}

pub fn observe(
    conn: u32,
    selected: usize,
    dead: bool,
    spears: Spears,
    boundary: &'static str,
    next: Option<&'static str>,
) {
    TRACK.with_borrow_mut(|map|{
        if spears.is_empty() && !map.contains_key(&conn){return;}
        let state=map.entry(conn).or_default();
        if state.spears!=spears {
            let last=state.last.unwrap_or("first_seen");
            let _= std::io::Write::write_fmt(&mut std::io::stderr(),format_args!(
              "[equipment-audit] conn={conn} last={last} boundary={boundary} selected={selected} dead={dead} before={:?} after={spears:?}\n",state.spears));
            state.spears=spears;
        }
        if next.is_some(){state.last=next;}
        if state.spears.is_empty(){map.remove(&conn);}
    })
}
