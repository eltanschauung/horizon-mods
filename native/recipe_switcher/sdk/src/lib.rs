//! Recipe Switcher: when the crafting grid matches more than one recipe, the outputs show as a row
//! of buttons over the crafting screen, and the one you click is what the grid makes, as Polymorph
//! (by TheIllusiveC4) does. The choice is kept for that set of recipes until you pick another.
//!
//! The native recipe choice hook supplies the matches and validates each result.
use mod_api::*;
use std::sync::{LazyLock, Mutex};
use std::time::{Duration, Instant};
use std::{collections::HashMap, sync::Arc};

pub const MOD_ID: &str = "recipe_switcher";

/// One recipe the grid matches: its id, and the item and count it makes (none: nothing).
pub type Choice = (String, ItemStack);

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

const CHANNEL: &str = "recipe_switcher:choose";
static PENDING: Mutex<Option<Vec<u8>>> = Mutex::new(None);
#[derive(Default)]
struct Preferences {
    offered: Vec<String>,
    selected: HashMap<String, String>,
}
impl Preferences {
    fn decide(&mut self, recipes: &[String], default: u32) -> u32 {
        if self.offered != recipes {
            self.offered = recipes.to_vec();
        }
        self.selected
            .get(&set_key(recipes))
            .and_then(|id| recipes.iter().position(|v| v == id))
            .map_or(default, |i| i as u32)
    }
    fn accept(&mut self, key: &str, id: &str) -> bool {
        if !self.offered.iter().any(|v| v == id) || key != set_key(&self.offered) {
            return false;
        }
        self.selected.insert(key.to_owned(), id.to_owned());
        true
    }
}
fn set_key(recipes: &[String]) -> String {
    let mut ids = recipes.to_vec();
    ids.sort_unstable();
    ids.join("|")
}
static PLAYERS: LazyLock<Mutex<HashMap<u128, Preferences>>> = LazyLock::new(Default::default);
struct Select;
impl IPayloadHandler for Select {
    fn handle(
        &self,
        bytes: PayloadBytes,
        ctx: &mut dyn IPayloadContext,
    ) -> Result<(), PayloadHandleError> {
        if bytes.0.len() <= 16384
            && let Ok(data) = std::str::from_utf8(&bytes.0)
            && let Some((key, id)) = data.split_once('\n')
            && let Ok(player) = ctx.player()
            && let Ok(mut state) = PLAYERS.lock()
            && let Some(p) = state.get_mut(&player.uuid())
        {
            p.accept(key, id);
        }
        Ok(())
    }
}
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

#[derive(Default)]
struct Mod;

#[mod_api::horizon_mod]
impl Hooks for Mod {
    fn register(&self, r: &mut dyn Registrar, _: &RegistrationContext) {
        r.payload_handlers()
            .registrar("1")
            .play_to_server(PayloadId(CHANNEL.into()), Arc::new(Select));
    }
    fn crafting_recipe_choice(
        &self,
        context: &dyn LoopContext,
        event: &mut CraftingRecipeChoiceEvent<'_>,
    ) {
        let Some(player) = event.player else { return };
        if event.recipes.len() < 2 || event.results.len() != event.recipes.len() {
            return;
        }
        match context.side() {
            LoopSide::Client => {
                event.choice = pick(
                    event
                        .recipes
                        .iter()
                        .cloned()
                        .zip(event.results.iter().cloned())
                        .collect(),
                ) as u32;
            }
            LoopSide::Server => {
                if let Ok(mut state) = PLAYERS.lock() {
                    event.choice = state
                        .entry(player)
                        .or_default()
                        .decide(event.recipes, event.choice);
                }
            }
            _ => {}
        }
    }
    fn client_tick_post(&self, host: &mut dyn ClientHost, _: &mut ClientTickPostEvent) {
        if let Some(data) = PENDING.lock().ok().and_then(|mut pending| pending.take()) {
            let _ = host.send_payload_to_server(&PayloadId(CHANNEL.into()), PayloadBytes(data));
        }
    }
    fn player_logged_out(&self, _: &mut dyn ServerHost, event: &mut PlayerLoggedOutEvent<'_>) {
        if let Ok(mut players) = PLAYERS.lock() {
            players.remove(&event.player);
        }
    }
    fn client_disconnecting(&self, _: &dyn ClientHost, _: &mut ClientDisconnectingEvent) {
        if let Ok(mut v) = LAST.lock() {
            *v = None;
        }
        if let Ok(mut v) = PENDING.lock() {
            *v = None;
        }
        if let Ok(mut v) = CHOSEN.lock() {
            v.clear();
        }
    }
    fn screen_render_post(&self, _host: &dyn ClientHost, event: &mut ScreenRenderPostEvent<'_>) {
        if !crafting_screen(event.screen) {
            return;
        }
        let Some((choices, at, _)) = showing() else {
            return;
        };
        let spots = buttons(event.screen.rect, choices.len());
        let [mx, my] = event.screen.mouse;
        let mut hover = None;
        for (i, (spot, choice)) in spots.iter().zip(&choices).enumerate() {
            let [x, y] = *spot;
            let edge = if i == at { 0xFFFF_D24A } else { 0xFF37_3737 };
            event.draw.fill([x - 1.0, y - 1.0, 18.0, 18.0], edge);
            event.draw.fill([x, y, 16.0, 16.0], 0xFF8B_8B8B);
            {
                let s = &choice.1;
                let label = (s.count() > 1).then(|| s.count().to_string());
                event.draw.gui_draw_item_with(s, [x, y], label.as_deref());
            }
            if (x..x + 16.0).contains(&mx) && (y..y + 16.0).contains(&my) {
                hover = Some(choice.0.clone());
            }
        }
        if let Some(id) = hover {
            let line = format!("Make with {id}");
            let w = event.draw.text_width(&line);
            event
                .draw
                .fill([mx + 8.0, my - 14.0, w + 6.0, 12.0], 0xF010_0010);
            event
                .draw
                .text(&line, [mx + 11.0, my - 12.0], 0xFFFF_FFFF, true);
        }
    }

    fn screen_mouse_button_pressed_pre(
        &self,
        _: &dyn ClientHost,
        event: &mut ScreenMouseButtonPressedPreEvent<'_>,
    ) -> Flow {
        if !crafting_screen(event.screen) || event.button != 0 {
            return Flow::Continue;
        }
        let Some((choices, _, key)) = showing() else {
            return Flow::Continue;
        };
        let [mx, my] = event.screen.mouse;
        for (spot, choice) in buttons(event.screen.rect, choices.len())
            .iter()
            .zip(&choices)
        {
            let [x, y] = *spot;
            if (x..x + 16.0).contains(&mx) && (y..y + 16.0).contains(&my) {
                let packet = format!("{}\n{}", key, choice.0).into_bytes();
                if packet.len() <= 16384
                    && let Ok(mut pending) = PENDING.lock()
                {
                    *pending = Some(packet);
                    choose(&key, &choice.0);
                }
                return Flow::Cancel;
            }
        }
        Flow::Continue
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn choices_are_scoped_to_the_player_and_current_matches() {
        let mut a = Preferences::default();
        let mut b = Preferences::default();
        let mut recipes = vec!["b:eye".to_string(), "a:block".to_string()];
        let key = set_key(&recipes);
        assert_eq!(a.decide(&recipes, 0), 0);
        assert!(!a.accept(&key, "x:unknown"));
        assert!(!a.accept("other", "a:block"));
        assert!(a.accept(&key, "a:block"));
        assert_eq!(a.decide(&recipes, 0), 1);
        assert_eq!(b.decide(&recipes, 0), 0);
        recipes.reverse();
        assert_eq!(a.decide(&recipes, 0), 0);
        recipes.push("c:other".into());
        assert_eq!(a.decide(&recipes, 1), 1);
        assert!(!a.accept(&key, "b:eye"));
    }
    #[test]
    fn buttons_sit_over_the_panel_at_its_right() {
        assert_eq!(
            buttons([100.0, 50.0, 176.0, 166.0], 2),
            vec![[240.0, 30.0], [258.0, 30.0]]
        );
        assert_eq!(buttons([0.0, 0.0, 176.0, 166.0], 20).len(), MOST);
    }
}
