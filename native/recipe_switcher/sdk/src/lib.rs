//! Recipe Switcher: when the crafting grid matches more than one recipe, the outputs show as a row
//! of buttons over the crafting screen, and the one you click is what the grid makes, as Polymorph
//! (by TheIllusiveC4) does. The choice is kept for that set of recipes until you pick another.
//!
//! The game makes the first recipe that matches; the mixins in `src/mixins` find every one that
//! matches, tell [`pick`] about them, and make the one picked.

use mod_api::*;
use std::collections::HashMap;
use std::sync::{LazyLock, Mutex};
use std::time::{Duration, Instant};

pub const MOD_ID: &str = "recipe_switcher";

/// One recipe the grid matches: its id, and the item and count it makes (none: nothing).
pub type Choice = (String, String, u32);

/// The last grid that matched more than one recipe: its recipes, when, and their set's key.
static LAST: Mutex<Option<(Vec<Choice>, Instant, String)>> = Mutex::new(None);
/// The recipe chosen for each set of recipes that clash, by the set's key.
static CHOSEN: LazyLock<Mutex<HashMap<String, String>>> = LazyLock::new(Default::default);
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
    let at = CHOSEN
        .lock()
        .ok()
        .and_then(|c| c.get(&key).cloned())
        .and_then(|id| choices.iter().position(|c| c.0 == id))
        .unwrap_or(0);
    if let Ok(mut last) = LAST.lock() {
        *last = Some((choices, Instant::now(), key));
    }
    at
}

/// The recipe `id` chosen for the set `key`.
pub fn choose(key: &str, id: &str) {
    if let Ok(mut c) = CHOSEN.lock() {
        c.insert(key.to_owned(), id.to_owned());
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
    fn buttons_sit_over_the_panel_at_its_right() {
        assert_eq!(buttons([100.0, 50.0, 176.0, 166.0], 2), vec![[240.0, 30.0], [258.0, 30.0]]);
        assert_eq!(buttons([0.0, 0.0, 176.0, 166.0], 20).len(), MOST);
    }
}
