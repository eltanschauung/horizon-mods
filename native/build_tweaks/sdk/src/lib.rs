//! Build Tweaks: placing tweaks after Effortless Building (by Requios), written anew for Horizon
//! (`placing`).
//!
//! - Turn Placed Blocks (unbound by default): the next blocks you place face the direction you chose, shown beside
//!   the crosshair.
//! - Build Beneath (B): a block used while looking at nothing goes under your feet, or in front
//!   of the block you stand on.
//! - Block Variety's scaffolds build sideways, as vanilla scaffolding does.
use mod_api::*;
use std::sync::Arc;

mod placing;

pub const MOD_ID: &str = "build_tweaks";

#[derive(Default)]
struct Mod;

#[mod_api::horizon_mod]
impl Hooks for Mod {
    fn register(&self, r: &mut dyn Registrar, _: &RegistrationContext) {
        placing::register(r);
        r.payload_handlers()
            .registrar("1")
            .optional()
            .play_to_server(PayloadId(placing::CHANNEL.into()), Arc::new(placing::Choice));
    }

    fn right_click_block(&self, host: HostSide, event: &mut RightClickBlockEvent<'_>) -> Flow {
        let HostSide::Server(host) = host else {
            return Flow::Continue;
        };
        if placing::scaffold(host, event.click) {
            *event.cancellation_result = InteractionResult::SuccessServer;
            return Flow::Cancel;
        }
        Flow::Continue
    }

    fn right_click_item(&self, host: HostSide, event: &mut RightClickItemEvent<'_>) -> Flow {
        let HostSide::Server(host) = host else {
            return Flow::Continue;
        };
        if placing::bridge(host, event) {
            *event.cancellation_result = InteractionResult::SuccessServer;
            return Flow::Cancel;
        }
        Flow::Continue
    }

    fn client_tick_post(&self, host: &mut dyn ClientHost, _: &mut ClientTickPostEvent) {
        placing::client_tick(host);
    }

    fn render_gui_post(&self, _: &dyn ClientHost, event: &mut RenderGuiPostEvent<'_>) {
        placing::draw(event);
    }

    /// A block a player placed, turned as they chose.
    fn entity_place(&self, host: &mut dyn ServerHost, event: &mut EntityPlaceEvent) -> Flow {
        placing::placed(host, event);
        Flow::Continue
    }

    fn level_tick_post(&self, host: HostSide<'_>, event: &mut LevelTickPostEvent) {
        if let HostSide::Server(host) = host {
            placing::level_tick(host, event.level);
        }
    }
}
