//! Backpacks for Horizon: one plain backpack of 54 slots, opened in hand or off your back.

mod backpack;
mod pocket;
mod throw;

use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, LazyLock, Mutex};
use std::time::{Duration, Instant};

use mod_api::{ClientHost, Flow, HostSide, Registrar, RegistrationContext, ServerHost, ServerTickEvent, ServerTickPhase};

#[derive(Default)]
struct Mod;

/// The screen of a menu no block opened: the backpack's. The game asks through `src/mixins`.
pub fn menu_screen(menu: &str) -> Option<mod_api::Screen> {
    backpack::screen(menu)
}

static TICKS: AtomicU64 = AtomicU64::new(0);
static LAST_CLICK: LazyLock<Mutex<HashMap<u128, Instant>>> = LazyLock::new(Default::default);

/// Both hands' clicks arrive: only the first of a quick pair counts.
fn fresh_click(player: u128) -> bool {
    let Ok(mut clicks) = LAST_CLICK.lock() else { return true };
    let now = Instant::now();
    let fresh = clicks.get(&player).is_none_or(|at| now.duration_since(*at) >= Duration::from_millis(250));
    clicks.insert(player, now);
    fresh
}

/// The payloads: the key to the server, who wears a backpack to the clients.
struct Packet(&'static str);

impl mod_api::IPayloadHandler for Packet {
    fn handle(&self, bytes: mod_api::PayloadBytes, context: &mut dyn mod_api::IPayloadContext) -> Result<(), mod_api::PayloadHandleError> {
        if self.0 == backpack::KEY_PAYLOAD {
            if let Ok(player) = context.player() {
                backpack::ask(player.uuid(), backpack::Asked::read(&bytes.0));
            }
        } else if context.client_host().is_ok() {
            backpack::receive_worn(&bytes.0);
        }
        Ok(())
    }
}

const RECIPE: &str = include_str!("../data/horizon_backpacks/recipe/backpack.json");
const RECIPE_TYPE: &str = "minecraft:crafting_shaped";

#[mod_api::horizon_mod]
impl mod_api::Hooks for Mod {
    fn register(&self, r: &mut dyn Registrar, _: &RegistrationContext) {
        backpack::register(r);
        let mut handlers = r.payload_handlers();
        let payloads = handlers.registrar("1");
        payloads
            .optional()
            .play_to_client(mod_api::PayloadId(backpack::WORN_PAYLOAD.into()), Some(Arc::new(Packet(backpack::WORN_PAYLOAD))));
        payloads
            .optional()
            .play_to_server(mod_api::PayloadId(backpack::KEY_PAYLOAD.into()), Arc::new(Packet(backpack::KEY_PAYLOAD)));
    }

    /// The recipe, handed to the server's data load: a native package's own `data/` recipes reach
    /// neither the crafting table nor JEI.
    fn data_pack_files(&self, _: &mut dyn ServerHost, event: &mut mod_api::DataPackFilesEvent<'_>) {
        event.files.push(("recipe/horizon_backpacks:backpack".to_owned(), RECIPE.as_bytes().to_vec()));
    }

    /// Its type sent to each joining player, for JEI and the recipe book.
    fn datapack_sync(&self, _: &mut dyn ServerHost, event: &mut mod_api::DatapackSyncEvent<'_>) {
        if !event.recipe_types.iter().any(|t| t == RECIPE_TYPE) {
            event.recipe_types.push(RECIPE_TYPE.to_owned());
        }
    }

    fn client_tick_post(&self, host: &mut dyn ClientHost, _: &mut mod_api::ClientTickPostEvent) {
        backpack::client_tick(host);
    }

    fn render_player_post(&self, host: &dyn ClientHost, event: &mut mod_api::RenderPlayerPostEvent<'_>) {
        backpack::draw_worn(host, event);
    }

    /// The backpacks asked for, opened once their player's level has ticked.
    fn level_tick_post(&self, host: HostSide<'_>, _: &mut mod_api::LevelTickPostEvent) {
        if let HostSide::Server(host) = host {
            backpack::level_tick(host);
        }
    }

    /// A stand a crash left behind goes as it loads.
    fn entity_join_level(
        &self,
        host: &mut dyn ServerHost,
        event: &mut mod_api::EntityJoinLevelEvent<'_>,
    ) -> Flow {
        if event.loaded_from_disk
            && event.kind == "minecraft:armor_stand"
            && host
                .entity(event.entity)
                .and_then(|e| e.tags(host))
                .is_some_and(|tags| tags.iter().any(|tag| tag == backpack::STAND_TAG))
        {
            return Flow::Cancel;
        }
        Flow::Continue
    }

    /// The drop key or a click outside in a menu of ours: the stack is thrown.
    fn menu_clicked(&self, host: &mut dyn ServerHost, event: &mut mod_api::MenuClickedEvent) {
        throw::clicked(host, event);
    }

    fn menu_closed(&self, host: &mut dyn ServerHost, event: &mut mod_api::MenuClosedEvent) {
        throw::closed(event.uuid, event.window);
        backpack::menu_closed(host, event);
    }

    fn living_drops(&self, host: &mut dyn ServerHost, event: &mut mod_api::LivingDropsEvent<'_>) -> Flow {
        pocket::living_drops(host, event);
        Flow::Continue
    }

    fn living_death_post(&self, host: &mut dyn ServerHost, event: &mut mod_api::LivingDeathPostEvent<'_>) {
        pocket::living_death_post(host, event);
    }

    fn server_tick(&self, host: &mut dyn ServerHost, event: &mut ServerTickEvent<'_>) {
        if matches!(event.phase, ServerTickPhase::ServerTickEnd { world_running: true }) {
            backpack::tick(host, TICKS.fetch_add(1, Ordering::Relaxed));
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_recipe_makes_the_backpack_and_its_type_is_synced() {
        assert!(super::RECIPE.contains(super::backpack::BACKPACK));
        assert!(super::RECIPE.contains(super::RECIPE_TYPE));
    }
}
