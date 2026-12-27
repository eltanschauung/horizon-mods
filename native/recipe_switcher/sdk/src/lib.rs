//! Recipe Switcher: when the crafting grid matches more than one recipe, the outputs show as a row
//! of buttons over the crafting screen, and the one you click is what the grid makes, as Polymorph
//! (by TheIllusiveC4) does. The choice is kept for that set of recipes until you pick another.
//!
//! The game makes the first recipe that matches; the hooks in `src/mixins` find every one that
//! matches, tell [`pick`] about them, and make the one picked.
//!
//! On a server (or for a guest in a LAN world) the server makes the result, so a choice is sent to
//! it ([`CHOOSE`]) and kept there for that player. The hooks tell [`acting`] whose grid it is; a
//! guest's inventory grid is made again once their choice arrives. On the client the grid's
//! matches are looked up as well, only to show the buttons.

use mod_api::*;
use std::collections::HashMap;
use std::cell::Cell;
use std::sync::{LazyLock, Mutex};
use std::time::{Duration, Instant};

pub const MOD_ID: &str = "recipe_switcher";

/// One recipe the grid matches: its id, and the item and count it makes (none: nothing).
pub type Choice = (String, String, u32);

/// The last grid that matched more than one recipe: its recipes, when, and their set's key.
static LAST: Mutex<Option<(Vec<Choice>, Instant, String)>> = Mutex::new(None);
/// The recipe chosen for each set of recipes that clash, by the set's key.
static CHOSEN: LazyLock<Mutex<HashMap<String, String>>> = LazyLock::new(Default::default);
/// Each player's choices on this server, by player and the set's key.
static CHOSEN_BY: LazyLock<Mutex<HashMap<u128, HashMap<String, String>>>> = LazyLock::new(Default::default);
/// Players whose inventory grid is to be made again, their choice having changed.
static REFRESH: Mutex<Vec<u128>> = Mutex::new(Vec::new());
/// Choices made on this client, still to send to the server: (set's key, recipe id).
static OUTBOX: Mutex<Vec<(String, String)>> = Mutex::new(Vec::new());
/// The channel a client tells the server its choice on.
pub const CHOOSE: &str = "recipe_switcher:choose";
const MOST_SETS: usize = 256;
const MOST_PLAYERS: usize = 512;

thread_local! {
    /// Whose grid the host is making a result for: a guest, or none for this game's own player.
    static ACTING: Cell<Option<u128>> = const { Cell::new(None) };
}

/// This game's own player, once known.
static LOCAL: Mutex<Option<u128>> = Mutex::new(None);

/// The mixins: the next grid is `who`'s (none: this game's own player).
pub fn acting(who: Option<u128>) {
    ACTING.with(|a| a.set(who));
}

/// Whose grid it is when it isn't this game's own player's.
fn someone_else() -> Option<u128> {
    let who = ACTING.with(Cell::get)?;
    (LOCAL.lock().ok().and_then(|l| *l) != Some(who)).then_some(who)
}

/// The choice for the set `key` of whoever's grid it is.
fn chosen(key: &str) -> Option<String> {
    match someone_else() {
        Some(who) => CHOSEN_BY.lock().ok()?.get(&who)?.get(key).cloned(),
        None => CHOSEN.lock().ok()?.get(key).cloned(),
    }
}

/// The server heard `who` choose recipe `id` for the set `key`.
pub fn chosen_by(who: u128, key: &str, id: &str) {
    if key.len() > 4096 || id.len() > 256 {
        return;
    }
    let Ok(mut all) = CHOSEN_BY.lock() else { return };
    if !all.contains_key(&who) && all.len() >= MOST_PLAYERS {
        return;
    }
    let mine = all.entry(who).or_default();
    if mine.len() >= MOST_SETS && !mine.contains_key(key) {
        return;
    }
    mine.insert(key.to_owned(), id.to_owned());
    if let Ok(mut r) = REFRESH.lock()
        && !r.contains(&who)
        && r.len() < 64
    {
        r.push(who);
    }
}

/// Whether player `who` chose a recipe for any set on this server.
pub fn has_choices(who: u128) -> bool {
    CHOSEN_BY.lock().is_ok_and(|all| all.get(&who).is_some_and(|mine| !mine.is_empty()))
}

/// The players whose inventory grid is to be made again.
pub fn take_refreshes() -> Vec<u128> {
    REFRESH.lock().map(|mut r| std::mem::take(&mut *r)).unwrap_or_default()
}

/// A choice on the wire: the set's key, a 0 byte, the recipe id.
pub fn encode(key: &str, id: &str) -> Vec<u8> {
    let mut out = key.as_bytes().to_vec();
    out.push(0);
    out.extend(id.as_bytes());
    out
}

pub fn decode(bytes: &[u8]) -> Option<(String, String)> {
    let at = bytes.iter().position(|b| *b == 0)?;
    let key = std::str::from_utf8(&bytes[..at]).ok()?;
    let id = std::str::from_utf8(&bytes[at + 1..]).ok()?;
    (!key.is_empty() && !id.is_empty()).then(|| (key.to_owned(), id.to_owned()))
}

struct ChoosePacket;

impl IPayloadHandler for ChoosePacket {
    fn handle(&self, bytes: PayloadBytes, context: &mut dyn IPayloadContext) -> Result<(), PayloadHandleError> {
        if let Ok(player) = context.player()
            && let Some((key, id)) = decode(&bytes.0)
        {
            chosen_by(player.uuid(), &key, &id);
        }
        Ok(())
    }
}

/// How long after a grid was matched its buttons still show.
const FRESH: Duration = Duration::from_millis(400);
const MOST: usize = 8;

/// The key of a set of recipes: their ids, sorted.
pub fn key_of(choices: &[Choice]) -> String {
    let mut ids: Vec<&str> = choices.iter().map(|c| c.0.as_str()).collect();
    ids.sort_unstable();
    ids.join("|")
}

/// The mixin: a grid matched every one of `choices`. Which of them it makes.
pub fn pick(choices: Vec<Choice>) -> usize {
    let key = key_of(&choices);
    let at = chosen(&key).and_then(|id| choices.iter().position(|c| c.0 == id)).unwrap_or(0);
    if someone_else().is_none()
        && let Ok(mut last) = LAST.lock()
    {
        *last = Some((choices, Instant::now(), key));
    }
    at
}

/// The recipe `id` chosen for the set `key`.
pub fn choose(key: &str, id: &str) {
    if let Ok(mut c) = CHOSEN.lock() {
        c.insert(key.to_owned(), id.to_owned());
    }
    if let Ok(mut o) = OUTBOX.lock()
        && o.len() < 16
    {
        o.push((key.to_owned(), id.to_owned()));
    }
}

/// The clash on show now: its recipes, the one chosen, and its key.
fn showing() -> Option<(Vec<Choice>, usize, String)> {
    let (choices, when, key) = LAST.lock().ok()?.clone()?;
    if when.elapsed() > FRESH || choices.len() < 2 {
        return None;
    }
    let at = CHOSEN
        .lock()
        .ok()
        .and_then(|c| c.get(&key).cloned())
        .and_then(|id| choices.iter().position(|c| c.0 == id))
        .unwrap_or(0);
    Some((choices, at, key))
}

/// Where the buttons go: a row over the screen's panel, at its right.
fn buttons(rect: [f32; 4], n: usize) -> Vec<[f32; 2]> {
    let n = n.min(MOST);
    (0..n)
        .map(|i| [rect[0] + rect[2] - 18.0 * (n - i) as f32, rect[1] - 20.0])
        .collect()
}

fn crafting_screen(screen: &ScreenView<'_>) -> bool {
    screen.id == "inventory" && screen.menu.is_none_or(|m| m == "minecraft:crafting")
}

fn stack(host: &dyn ClientHost, item: &str, count: u32) -> Option<ItemStack> {
    let id = Identifier::parse(item).ok()?;
    ItemStack::new(host.item_key(&id)?, count.max(1))
}

#[derive(Default)]
struct Mod;

#[mod_api::horizon_mod]
impl Hooks for Mod {
    fn register(&self, reg: &mut dyn Registrar, _: &RegistrationContext) {
        let mut handlers = reg.payload_handlers();
        let payloads = handlers.registrar("1");
        payloads.optional().play_to_server(PayloadId(CHOOSE.into()), std::sync::Arc::new(ChoosePacket));
    }

    fn client_tick_post(&self, host: &mut dyn ClientHost, _: &mut ClientTickPostEvent) {
        let me = host.local_player().map(|p| p.uuid());
        if let Ok(mut l) = LOCAL.lock()
            && *l != me
        {
            *l = me;
        }
        let out: Vec<(String, String)> = OUTBOX.lock().map(|mut o| std::mem::take(&mut *o)).unwrap_or_default();
        for (key, id) in out {
            let _ = host.send_payload_to_server(&PayloadId(CHOOSE.into()), PayloadBytes(encode(&key, &id)));
        }
    }

    fn screen_render_post(&self, host: &dyn ClientHost, event: &mut ScreenRenderPostEvent<'_>) {
        if !crafting_screen(event.screen) {
            return;
        }
        let Some((choices, at, _)) = showing() else { return };
        let spots = buttons(event.screen.rect, choices.len());
        let [mx, my] = event.screen.mouse;
        let mut hover = None;
        for (i, (spot, choice)) in spots.iter().zip(&choices).enumerate() {
            let [x, y] = *spot;
            let edge = if i == at { 0xFFFF_D24A } else { 0xFF37_3737 };
            event.draw.fill([x - 1.0, y - 1.0, 18.0, 18.0], edge);
            event.draw.fill([x, y, 16.0, 16.0], 0xFF8B_8B8B);
            if let Some(s) = stack(host, &choice.1, choice.2) {
                let label = (choice.2 > 1).then(|| choice.2.to_string());
                event.draw.gui_draw_item_with(&s, [x, y], label.as_deref());
            }
            if (x..x + 16.0).contains(&mx) && (y..y + 16.0).contains(&my) {
                hover = Some(choice.0.clone());
            }
        }
        if let Some(id) = hover {
            let line = format!("Make with {id}");
            let w = event.draw.text_width(&line);
            event.draw.fill([mx + 8.0, my - 14.0, w + 6.0, 12.0], 0xF010_0010);
            event.draw.text(&line, [mx + 11.0, my - 12.0], 0xFFFF_FFFF, true);
        }
    }

    fn screen_mouse_button_pressed_pre(&self, _: &dyn ClientHost, event: &mut ScreenMouseButtonPressedPreEvent<'_>) -> Flow {
        if !crafting_screen(event.screen) || event.button != 0 {
            return Flow::Continue;
        }
        let Some((choices, _, key)) = showing() else { return Flow::Continue };
        let [mx, my] = event.screen.mouse;
        for (spot, choice) in buttons(event.screen.rect, choices.len()).iter().zip(&choices) {
            let [x, y] = *spot;
            if (x..x + 16.0).contains(&mx) && (y..y + 16.0).contains(&my) {
                choose(&key, &choice.0);
                return Flow::Cancel;
            }
        }
        Flow::Continue
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn c(id: &str, item: &str) -> Choice {
        (id.into(), item.into(), 1)
    }

    #[test]
    fn the_first_is_made_until_another_is_chosen() {
        let set = vec![c("b:eye", "b:eye"), c("a:pearl_block", "a:pearl_block")];
        assert_eq!(pick(set.clone()), 0);
        choose(&key_of(&set), "a:pearl_block");
        assert_eq!(pick(set.clone()), 1);
        // The same set in another order is the same clash.
        let turned = vec![set[1].clone(), set[0].clone()];
        assert_eq!(pick(turned), 0);
        let (shown, at, _) = showing().unwrap();
        assert_eq!((shown.len(), at), (2, 0));
    }

    #[test]
    fn each_player_on_a_server_has_their_own_choice() {
        let set = vec![c("x:one", "x:one"), c("x:two", "x:two")];
        let key = key_of(&set);
        chosen_by(7, &key, "x:two");
        acting(Some(7));
        assert_eq!(pick(set.clone()), 1);
        acting(Some(8));
        assert_eq!(pick(set.clone()), 0);
        // This game's own player, named by id, uses this game's choices.
        *LOCAL.lock().unwrap() = Some(8);
        choose(&key, "x:two");
        assert_eq!(pick(set.clone()), 1);
        *LOCAL.lock().unwrap() = None;
        OUTBOX.lock().unwrap().clear();
        CHOSEN.lock().unwrap().clear();
        acting(None);
        assert_eq!(take_refreshes(), vec![7]);
        assert_eq!(decode(&encode("a|b", "a")), Some(("a|b".into(), "a".into())));
        assert_eq!(decode(b"nozero"), None);
    }

    #[test]
    fn buttons_sit_over_the_panel_at_its_right() {
        assert_eq!(buttons([100.0, 50.0, 176.0, 166.0], 2), vec![[240.0, 30.0], [258.0, 30.0]]);
        assert_eq!(buttons([0.0, 0.0, 176.0, 166.0], 20).len(), MOST);
    }
}
