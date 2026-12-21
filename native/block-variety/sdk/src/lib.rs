//! Block Variety's native part: the chisel, the one way between a group's blocks of Chipped and
//! Chisel (there are no Chipped workbenches), and Block Carpentry's frames (`frames`).
//!
//! - Right-click with the chisel: its menu (`chisel_menu`), as Chisel's own: put blocks in its slot
//!   and every block of their group shows beside it, with a search. Click one, and the stack in
//!   the slot becomes it; right-click, and one block does; Ctrl-click, and every stack of that
//!   block in your inventory does too.
//! - Right-click a placed block of a group with the chisel: it becomes the group's next block
//!   (sneaking, the one before), keeping its facing, connections and the rest of its state.
//! - The scaffolds are a group of their own (`scaffolds`): a metal's blocks chisel into its
//!   scaffold, but a scaffold only chisels into other scaffolds, so they can't turn iron into gold.
//! - Copper never ages, and honeycomb doesn't wax it (`copper`); every stage chisels into every other.
//! - MrCrayfish's Furniture Mod: Refurbished's furniture (`furniture`): its seats are sat on, its sinks
//!   give water, and its tables join up.
use mod_api::*;
use std::sync::Arc;

mod chisel_menu;
mod chisel_ui;
mod copper;
mod frames;
mod furniture;
mod furniture_ids;
mod groups;
mod jei;
mod loot;
mod slabs;
mod names;
mod scaffolds;
mod trash;

#[derive(Default)]
struct Mod;

const CHISEL: &str = "block_variety:chisel";
/// The menu's sound and the chisel's, on a block.
const CLICK: &str = "minecraft:ui.button.click";
const CHIP: &str = "minecraft:block.stone.hit";
/// The group `block` is in, if any.
fn group_of(block: &str) -> Option<&'static [&'static str]> {
    if let Some(g) = scaffolds::group(block) {
        return Some(g);
    }
    groups::GROUPS.iter().copied().find(|g| g.contains(&block))
}

/// The block after `block` in its group (before it when `back`), round to the start.
fn step(block: &str, back: bool) -> Option<&'static str> {
    let g = group_of(block)?;
    let i = g.iter().position(|b| *b == block)?;
    let n = g.len();
    Some(g[if back { (i + n - 1) % n } else { (i + 1) % n }])
}

/// What the menu offers of a group: its blocks that have an item.
fn entries(group: &'static [&'static str]) -> Vec<&'static str> {
    group
        .iter()
        .copied()
        .filter(|b| !groups::ITEMLESS.contains(b))
        .collect()
}

pub fn item_key(host: &dyn Host, id: &str) -> Option<ItemKey> {
    host.item_key(&Identifier::parse_namespaced(id)?)
}

fn play(host: &mut dyn ServerHost, player: PlayerRef, sound: &str) {
    if let (Some(level), Some(at)) = (player.level(host), player.entity().position(host)) {
        level.play_sound(host, sound, at, SoundSource::Blocks, 0.6, 1.0);
    }
}

struct Frame;
#[mod_api::horizon_part]
impl BlockPart for Frame {}
#[mod_api::horizon_part]
impl BlockEntityPart for Frame {
    fn block_entity_view_distance(&self, _: &dyn ClientHost, event: &mut BlockEntityViewDistanceEvent<'_>) {
        // The engine still restricts submissions to drawn sections.
        event.distance = 1024.0;
    }

    fn block_entity_ticks(&self, _: &dyn Host, event: &mut BlockEntityTicksEvent<'_>) {
        event.ticks |= frames::ticks(event.block);
    }

    fn block_entity_tick(&self, host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent<'_>) {
        frames::tick(host, event);
    }

    fn block_entity_update_tag(
        &self,
        event: &mut BlockEntityUpdateTagEvent<'_>,
    ) -> Option<Compound> {
        frames::update_tag(event)
    }

    fn block_entity_submit(&self, host: &dyn ClientHost, event: &mut BlockEntitySubmitEvent<'_>) {
        frames::submit(host, event);
    }
}

struct Trash;
#[mod_api::horizon_part]
impl BlockPart for Trash {}
#[mod_api::horizon_part]
impl BlockEntityPart for Trash {
    fn block_entity_ticks(&self, _: &dyn Host, event: &mut BlockEntityTicksEvent<'_>) {
        event.ticks |= trash::ticks(event.block);
    }

    fn block_entity_tick(&self, host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent<'_>) {
        trash::tick(host, event);
    }

    fn menu_button(&self, host: &mut dyn ServerHost, event: &mut MenuButtonEvent<'_>) {
        trash::menu_button(host, event);
    }

    fn screen(&self, _: &dyn Host, event: &mut ScreenEvent<'_>) -> Option<Screen> {
        trash::screen(event.block)
    }

    fn screen_draw(&self, host: &dyn ClientHost, event: &mut ScreenDrawEvent<'_>) {
        trash::draw(host, event.block, event.data, event.draw, event.origin);
    }

    fn screen_click(&self, _: &dyn ClientHost, event: &mut ScreenClickEvent<'_>) -> Option<i32> {
        trash::click(event.block, event.at)
    }
}

struct Choose;
impl IPayloadHandler for Choose {
    fn handle(
        &self,
        bytes: PayloadBytes,
        ctx: &mut dyn IPayloadContext,
    ) -> Result<(), PayloadHandleError> {
        if bytes.0.len() <= 300
            && let Some((target, how)) = chisel_ui::decode_choose(&bytes.0)
            && let Ok(player) = ctx.player()
            && let Ok(host) = ctx.server_host()
            && chisel_menu::is_open(player.uuid())
            && chisel_menu::choose(host, player, &target, how)
        {
            play(host, player, CHIP);
            chisel_menu::watch(host, player);
        }
        Ok(())
    }
}

struct Held;
impl IPayloadHandler for Held {
    fn handle(
        &self,
        bytes: PayloadBytes,
        _: &mut dyn IPayloadContext,
    ) -> Result<(), PayloadHandleError> {
        if let Some((held, count)) = chisel_ui::decode_open(&bytes.0) {
            chisel_menu::set_held(held, count);
        }
        Ok(())
    }
}

fn blink() -> bool {
    let ms = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_millis());
    ms / 500 % 2 == 0
}

#[mod_api::horizon_mod]
impl Hooks for Mod {
    fn register_block_tint_sources(
        &self, _: &RegistrationContext, event: &mut RegisterBlockTintSourcesEvent<'_>,
    ) {
        event.sources.register(vec![VanillaTint::Grass.into()], vec![slabs::GRASS.into()]);
    }

    fn register(&self, r: &mut dyn Registrar, _: &RegistrationContext) {
        slabs::register(r);
        let frame = r.block_entity_type("frame").blocks(groups::FRAMES).build();
        let trash = r
            .block_entity_type("item_trash_can")
            .blocks(&[trash::BLOCK])
            .build();
        let _ = r.block_entity_part(&frame, Frame);
        let _ = r.block_entity_part(&trash, Trash);
        for &block in copper::WEATHERING {
            let key = r.block_key(block);
            r.block_part(key, copper::Unaging);
        }
        for &block in furniture_ids::TABLES {
            let key = r.block_key(block);
            r.block_part(key, furniture::Table);
        }
        for &block in groups::FRAMES.iter().chain(std::iter::once(&trash::BLOCK)) {
            if let Some(container) = frames::container(block).or_else(|| trash::container(block)) {
                let key = r.block_key(block);
                r.block_container(&key, container);
            }
        }
        r.payload_handlers()
            .registrar("1")
            .optional()
            .play_to_server(PayloadId(chisel_ui::CHOOSE.into()), Arc::new(Choose))
            .play_to_client(PayloadId(chisel_ui::HELD.into()), Some(Arc::new(Held)));
        // The chisel keeps one stack, its menu's slot.
        let chisel = r.item_key(CHISEL);
        r.item_container(&chisel, |_: &dyn Host| Some(1));
    }

    /// Seats whose sitters got up go.
    fn server_tick(&self, host: &mut dyn ServerHost, event: &mut ServerTickEvent<'_>) {
        if matches!(event.phase, ServerTickPhase::ServerTickEnd { .. }) {
            furniture::tick(host);
        }
    }

    fn break_block(&self, host: &mut dyn ServerHost, event: &mut BreakBlockEvent<'_>) -> Flow {
        if host
            .block_state_string(event.state)
            .is_some_and(|state| frames::is_frame(state.split('[').next().unwrap_or(&state)))
        {
            frames::destroy_block(host, event);
        }
        Flow::Continue
    }

    fn right_click_block(&self, host: HostSide, event: &mut RightClickBlockEvent<'_>) -> Flow {
        let HostSide::Server(host) = host else {
            return Flow::Continue;
        };
        let click = event.click;
        let Some(player) = host.player(click.player) else {
            return Flow::Continue;
        };
        let Some(level) = player.level(host) else {
            return Flow::Continue;
        };
        let Some(state) = level
            .block_state(host, click.pos)
            .and_then(|state| host.block_state_string(state))
        else {
            return Flow::Continue;
        };
        let (block, props) = match state.find('[') {
            Some(i) => state.split_at(i),
            None => (state.as_str(), ""),
        };
        // Furniture: a seat sat on with an empty hand (not sneaking), a sink filling a bucket or bottle.
        if let Some(height) = furniture::seat_height(block)
            && click.stack.is_none()
            && !player.is_secondary_use_active(host).unwrap_or(false)
            && furniture::sit(host, player, level, click.pos, height)
        {
            *event.cancellation_result = InteractionResult::Success;
            return Flow::Cancel;
        }
        if furniture::is_sink(block)
            && let Some(item) = click.stack.map(|stack| stack.item().id(host))
            && furniture::fill(host, player, level, click.pos, click.hand, &item)
        {
            *event.cancellation_result = InteractionResult::Success;
            return Flow::Cancel;
        }
        // Honeycomb waxes nothing: copper doesn't age, so it has no waxed form.
        if copper::weathers(block)
            && click.stack.is_some_and(|stack| stack.item().id(host) == "minecraft:honeycomb")
        {
            *event.cancellation_result = InteractionResult::Pass;
            return Flow::Cancel;
        }
        let chisel = click
            .stack
            .is_some_and(|stack| stack.item().id(host) == CHISEL);
        let used = if chisel {
            if let Some(next) = step(block, player.is_secondary_use_active(host).unwrap_or(false))
                && let Some(state) = host
                    .block_state_id(&format!("{next}{props}"))
                    .or_else(|| host.block_state_id(next))
                && level
                    .set_block(
                        host,
                        click.pos,
                        state,
                        BlockUpdateFlags::CLIENTS | BlockUpdateFlags::NEIGHBORS,
                    )
                    .unwrap_or(false)
            {
                level.play_sound(
                    host,
                    CHIP,
                    click.pos.map(|x| f64::from(x) + 0.5),
                    SoundSource::Blocks,
                    0.6,
                    1.0,
                );
                true
            } else {
                false
            }
        } else {
            frames::is_frame(block) && frames::click(host, player, level, &state, click)
        };
        if used {
            *event.cancellation_result = InteractionResult::SuccessServer;
            Flow::Cancel
        } else {
            Flow::Continue
        }
    }

    fn right_click_item(&self, host: HostSide, event: &mut RightClickItemEvent<'_>) -> Flow {
        let HostSide::Server(host) = host else {
            return Flow::Continue;
        };
        if event.click.hand != Hand::Main || event.click.stack.item().id(host) != CHISEL {
            return Flow::Continue;
        }
        let Some(player) = host.player(event.click.player) else {
            return Flow::Continue;
        };
        if chisel_menu::open(host, player) {
            play(host, player, CLICK);
        }
        *event.cancellation_result = InteractionResult::Consume;
        Flow::Cancel
    }

    /// The chisel's groups handed to JEI, when it is installed (`jei`).
    fn loot_table_load(&self, _: &dyn DataLoadContext, event: &mut LootTableLoadEvent<'_>) {
        loot::fix_block_loot_conditions(event.id, event.table);
    }

    fn client_setup(&self, host: &mut dyn ClientHost, _: &mut ClientSetupEvent) {
        jei::publish(host);
    }

    fn client_resources_reloaded(&self, host: &mut dyn ClientHost, _: &mut ClientResourcesReloadedEvent) {
        jei::publish(host);
    }

    /// Sends what the menu chose.
    fn client_tick_post(&self, host: &mut dyn ClientHost, _: &mut ClientTickPostEvent) {
        let out = chisel_ui::OUTBOX
            .lock()
            .map(|mut o| std::mem::take(&mut *o))
            .unwrap_or_default();
        for (channel, data) in out {
            let _ = host.send_payload_to_server(&PayloadId(channel.into()), PayloadBytes(data));
        }
    }

    /// The client hears what is in the chisel's slot as it changes.
    fn player_tick_post(&self, host: HostSide, event: &mut PlayerTickPostEvent) {
        if let HostSide::Server(host) = host {
            chisel_menu::watch(host, event.player);
        }
    }

    fn menu_closed(&self, _: &mut dyn ServerHost, event: &mut MenuClosedEvent) {
        chisel_menu::closed(event.uuid);
    }

    fn screen_render_post(&self, host: &dyn ClientHost, event: &mut ScreenRenderPostEvent<'_>) {
        if chisel_menu::ours(event.screen.menu) {
            chisel_menu::draw(host, event.draw, event.screen.rect, event.screen.mouse, blink());
        }
    }

    fn screen_char_typed_pre(&self, _: &dyn ClientHost, event: &mut ScreenCharTypedPreEvent<'_>) -> Flow {
        if !chisel_menu::ours(event.screen.menu) || !chisel_menu::typing() {
            return Flow::Continue;
        }
        chisel_menu::typed(event.c);
        Flow::Cancel
    }

    /// While the search is being typed in, keys are its (E doesn't close the menu); Escape still
    /// closes it.
    fn screen_key_pressed_pre(&self, _: &dyn ClientHost, event: &mut ScreenKeyPressedPreEvent<'_>) -> Flow {
        if !chisel_menu::ours(event.screen.menu) || !chisel_menu::typing() || event.key == "key.keyboard.escape" {
            return Flow::Continue;
        }
        chisel_menu::key(event.key);
        Flow::Cancel
    }

    fn screen_mouse_button_pressed_pre(&self, _: &dyn ClientHost, event: &mut ScreenMouseButtonPressedPreEvent<'_>) -> Flow {
        let ctrl = event.modifiers & 2 != 0;
        if chisel_menu::ours(event.screen.menu)
            && chisel_menu::pressed(event.screen.rect, event.screen.mouse, event.button, ctrl)
        {
            Flow::Cancel
        } else {
            Flow::Continue
        }
    }

    fn screen_mouse_button_released_pre(&self, _: &dyn ClientHost, event: &mut ScreenMouseButtonReleasedPreEvent<'_>) -> Flow {
        if chisel_menu::ours(event.screen.menu) {
            chisel_menu::released();
        }
        Flow::Continue
    }

    fn screen_mouse_dragged_pre(&self, _: &dyn ClientHost, event: &mut ScreenMouseDraggedPreEvent<'_>) -> Flow {
        if chisel_menu::ours(event.screen.menu) && chisel_menu::dragged(event.screen.rect, event.screen.mouse) {
            Flow::Cancel
        } else {
            Flow::Continue
        }
    }

    fn screen_mouse_scrolled_pre(&self, _: &dyn ClientHost, event: &mut ScreenMouseScrolledPreEvent<'_>) -> Flow {
        if chisel_menu::ours(event.screen.menu)
            && chisel_menu::scrolled(event.screen.rect, event.screen.mouse, event.scroll[1])
        {
            Flow::Cancel
        } else {
            Flow::Continue
        }
    }
}

/// The chisel menu's screen, for the `chisel-menu-screen` mixin.
pub fn menu_screen(menu: &str) -> Option<mod_api::Screen> {
    chisel_menu::screen(menu)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn obsidian_variants_go_round() {
        let g = group_of("minecraft:obsidian").expect("obsidian is a group");
        assert!(g.len() > 30, "{}", g.len());
        assert_eq!(g[0], "minecraft:obsidian");
        let last = g[g.len() - 1];
        assert_eq!(step(last, false), Some("minecraft:obsidian"));
        assert_eq!(step("minecraft:obsidian", true), Some(last));
        assert_eq!(
            step("block_variety:obsidian_1", false).map(|b| b != "block_variety:obsidian_1"),
            Some(true)
        );
    }

    #[test]
    fn every_stage_of_copper_chisels_into_every_other() {
        let group = group_of("minecraft:copper_block").unwrap();
        for stage in ["minecraft:exposed_copper", "minecraft:weathered_cut_copper", "minecraft:oxidized_copper_grate"] {
            assert!(group.contains(&stage), "{stage}");
        }
        assert!(group.iter().all(|b| !b.starts_with("minecraft:waxed_")));
        assert!(group_of("minecraft:waxed_copper_block").is_none());
        assert!(copper::weathers("minecraft:exposed_copper_bulb") && !copper::weathers("minecraft:waxed_copper_block"));
    }

    #[test]
    fn every_block_is_in_one_group() {
        let mut seen = std::collections::HashSet::new();
        for g in groups::GROUPS {
            assert!(g.len() > 1 || !g[0].starts_with("minecraft:"), "{g:?}");
            for b in *g {
                assert!(seen.insert(*b), "{b} is in two groups");
            }
        }
        assert!(
            group_of("minecraft:crying_obsidian")
                .unwrap()
                .iter()
                .all(|b| b.contains("crying_obsidian"))
        );
    }

    #[test]
    fn a_family_chisels_into_one_another() {
        let basalt = group_of("minecraft:smooth_basalt").expect("smooth basalt is chiselled");
        assert!(basalt.contains(&"minecraft:basalt") && basalt.contains(&"minecraft:polished_basalt"));
        assert!(basalt.contains(&"block_variety:basalt_1"));
        let cobble = group_of("minecraft:mossy_cobblestone").unwrap();
        assert_eq!(cobble[0], "minecraft:cobblestone");
        assert!(cobble.contains(&"block_variety:cobblestone_1"));
        assert_eq!(group_of("minecraft:cracked_stone_bricks").unwrap()[0], "minecraft:stone");
        assert_eq!(group_of("minecraft:cobbled_deepslate").unwrap()[0], "minecraft:deepslate");
        assert_eq!(group_of("minecraft:cut_sandstone").unwrap()[0], "minecraft:sandstone");
        assert_eq!(group_of("minecraft:quartz_pillar").unwrap()[0], "minecraft:quartz_block");
    }

    #[test]
    fn wall_torches_turn_but_are_not_offered() {
        let g = group_of("minecraft:wall_torch").expect("wall torches are a group");
        assert!(g.len() > 1);
        assert!(entries(g).is_empty());
        assert!(entries(group_of("minecraft:torch").unwrap()).len() > 1);
    }
}
