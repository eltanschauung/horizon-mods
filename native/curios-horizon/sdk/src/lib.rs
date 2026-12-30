pub mod api;
mod inline;
mod menu;
mod throw;
pub mod quick_equip;

use std::sync::atomic::{AtomicBool, AtomicU16, Ordering::Relaxed};
use std::sync::{LazyLock, Mutex};
use std::{cell::Cell, collections::HashSet};

use mod_api::*;

use api::{ACCESSORIES, ALL_SLOTS, ENABLED, Slot};

const ID: &str = "curios_horizon";
const CONFIG: &str = include_str!("slots.toml");
static SERVER_MASK: AtomicU16 = AtomicU16::new(ALL_SLOTS);
static CONFIG_CHANGED: AtomicBool = AtomicBool::new(false);
pub(crate) static OPEN_REQUESTED: AtomicBool = AtomicBool::new(false);
static CLIENT_MASK: AtomicU16 = AtomicU16::new(0);
static OPEN_ON_TICK: LazyLock<Mutex<HashSet<u128>>> = LazyLock::new(Default::default);

fn server_mask() -> u16 {
    SERVER_MASK.load(Relaxed)
}

fn update_config(file: &ConfigFile) {
    if file.mod_id != ID || file.kind != ConfigKind::Server {
        return;
    }
    if let Some(mask) = parse_slots(&file.text) {
        if SERVER_MASK.swap(mask, Relaxed) != mask {
            CONFIG_CHANGED.store(true, Relaxed);
        }
    } else {
        eprintln!("Curios Horizon: invalid slots.toml; retaining the previous slot configuration");
    }
}

fn parse_slots(text: &str) -> Option<u16> {
    let mut mask = ALL_SLOTS;
    let mut seen = 0;
    let mut section = false;
    for line in text.lines() {
        let line = line.split('#').next()?.trim();
        if line.is_empty() {
            continue;
        }
        if line == "[slots]" && !section {
            section = true;
            continue;
        }
        let (key, value) = line.split_once('=')?;
        let slot = Slot::ALL
            .into_iter()
            .find(|slot| slot.name() == key.trim())?;
        let bit = 1 << slot as u8;
        if !section || seen & bit != 0 {
            return None;
        }
        seen |= bit;
        match value.trim() {
            "true" => {}
            "false" => mask &= !bit,
            _ => return None,
        }
    }
    Some(mask)
}

#[derive(Default)]
struct Curios;

#[mod_api::horizon_mod]
impl Hooks for Curios {
    fn register(&self, reg: &mut dyn Registrar, _: &RegistrationContext) {
        menu::register(reg);
        quick_equip::register(reg);
        inline::register(reg);
        for n in 1..=Slot::ALL.len() {
            reg.menu_part(&format!("{}{n}", menu::PREFIX), SlotRules);
        }
    }

    fn register_configs(&self, _: HostSide<'_>, event: &mut RegisterConfigsEvent<'_>) {
        event
            .configs
            .push(Config::new(ID, ConfigKind::Server, CONFIG).file("curios_horizon/slots.toml"));
    }

    fn config_loading(&self, _: HostSide<'_>, event: &mut ConfigLoadingEvent<'_>) {
        update_config(event.config);
    }

    fn config_reloading(&self, _: HostSide<'_>, event: &mut ConfigReloadingEvent<'_>) {
        update_config(event.config);
    }

    fn level_tick_post(&self, host: HostSide<'_>, _: &mut LevelTickPostEvent) {
        let HostSide::Server(host) = host else { return };
        if CONFIG_CHANGED.swap(false, Relaxed) {
            menu::close_all(host);
            for player in host.players().server_players() {
                let _ = ENABLED.set(host, Holder::Player(player.uuid()), server_mask());
            }
        }
        // Command callbacks may have the guest's state swapped into the engine.
        // Open against its normal network record after the command has unwound.
        let requests = std::mem::take(&mut *OPEN_ON_TICK.lock().expect("accessory requests"));
        for uuid in requests {
            if let Some(player) = host.player(uuid) {
                if player
                    .level(host)
                    .is_some_and(|level| level.dimension_id() == host.dimension())
                {
                    if player.game_mode(host) == Some(GameMode::Creative) {
                        hand_back_dropped(host, player);
                    }
                    menu::open(host, player);
                } else {
                    OPEN_ON_TICK
                        .lock()
                        .expect("accessory requests")
                        .insert(uuid);
                }
            }
        }
    }

    fn player_logged_in(&self, host: &mut dyn ServerHost, event: &mut PlayerLoggedInEvent<'_>) {
        let _ = ENABLED.set(host, Holder::Player(event.player), server_mask());
    }

    fn player_logged_out(&self, host: &mut dyn ServerHost, event: &mut PlayerLoggedOutEvent<'_>) {
        menu::close(host, event.player, None);
    }

    fn server_stopping(&self, host: &mut dyn ServerHost, _: &mut ServerStoppingEvent) {
        menu::close_all(host);
        SERVER_MASK.store(ALL_SLOTS, Relaxed);
        CONFIG_CHANGED.store(false, Relaxed);
        OPEN_ON_TICK.lock().expect("accessory requests").clear();
    }

    fn entity_join_level(
        &self,
        host: &mut dyn ServerHost,
        event: &mut EntityJoinLevelEvent<'_>,
    ) -> Flow {
        if event.loaded_from_disk
            && event.kind == "minecraft:armor_stand"
            && host
                .entity(event.entity)
                .and_then(|e| e.tags(host))
                .is_some_and(|tags| tags.iter().any(|tag| tag == menu::STAND_TAG))
        {
            return Flow::Cancel;
        }
        Flow::Continue
    }

    fn register_commands(&self, _: &mut dyn ServerHost, event: &mut RegisterCommandsEvent<'_>) {
        event.commands.push(Command::new("curios"));
    }

    fn run_mod_command(
        &self,
        host: &mut dyn ServerHost,
        event: &mut RunModCommandEvent<'_>,
    ) -> Flow {
        if event.command.literals.as_slice() != ["curios"] {
            return Flow::Continue;
        }
        if let CommandSource::Player { player, .. } = event.source {
            OPEN_ON_TICK
                .lock()
                .expect("accessory requests")
                .insert(player.uuid());
        }
        Flow::Cancel
    }

    /// The drop key or a click outside in a menu of ours: the stack is thrown.
    fn menu_clicked(&self, host: &mut dyn ServerHost, event: &mut mod_api::MenuClickedEvent) {
        throw::clicked(host, event);
    }

    fn menu_closed(&self, host: &mut dyn ServerHost, event: &mut MenuClosedEvent) {
        throw::closed(event.uuid, event.window);
        menu::close(host, event.uuid, Some(event.window));
    }

    fn living_drops(&self, host: &mut dyn ServerHost, event: &mut LivingDropsEvent<'_>) -> Flow {
        let Some(uuid) = event.player else {
            return Flow::Continue;
        };
        if host.game_rule("minecraft:keep_inventory") != Ok(GameRuleValue::Bool(false)) {
            return Flow::Continue;
        }
        let Some(at) = host.player(uuid).and_then(|p| p.entity().position(host)) else {
            return Flow::Continue;
        };
        let holder = Holder::Player(uuid);
        let Ok(Some(mut saved)) = ACCESSORIES.get_existing(host, holder) else {
            return Flow::Continue;
        };
        let mut drops = Vec::new();
        for slot in menu::slots(server_mask()) {
            if let Some(cell) = saved.get_mut(slot as usize)
                && let Some(stack) = cell
                    .as_ref()
                    .and_then(|(item, count)| item.to_stack(*count))
                && !api::bound(host, &stack)
            {
                *cell = None;
                drops.push(ItemDrop::new(stack, at, [0.0, 0.18, 0.0], 40).with_thrower(Some(uuid)));
            }
        }
        if !drops.is_empty() && ACCESSORIES.set(host, holder, saved).is_ok() {
            event.drops.extend(drops);
        }
        Flow::Continue
    }

    fn living_death_post(&self, host: &mut dyn ServerHost, event: &mut LivingDeathPostEvent<'_>) {
        if host.game_rule("minecraft:keep_inventory") != Ok(GameRuleValue::Bool(false)) {
            return;
        }
        let Some(player) = host
            .players()
            .server_players()
            .into_iter()
            .find(|player| player.entity().id() == event.entity)
        else {
            return;
        };
        let (Some(level), Some([x, y, z])) = (player.level(host), player.entity().position(host))
        else {
            return;
        };
        if player.game_mode(host) == Some(GameMode::Spectator) {
            return;
        }
        let holder = Holder::Player(player.uuid());
        // Some SDK player-death paths don't emit LivingDrops. Values already
        // transferred to that list are empty here. Journal the fallback item
        // spawns with the attachment write, so refusal cannot consume gear.
        let _ = host.transaction(|host, _| {
            let Some(mut saved) = ACCESSORIES.get_existing(host, holder).map_err(|_| ())? else {
                return Ok(());
            };
            let mut changed = false;
            for slot in menu::slots(server_mask()) {
                let Some(cell) = saved.get_mut(slot as usize) else {
                    continue;
                };
                let Some(stack) = cell
                    .as_ref()
                    .and_then(|(item, count)| item.to_stack(*count))
                else {
                    continue;
                };
                if api::bound(host, &stack) {
                    continue;
                }
                if level
                    .spawn_item_with_motion(host, x, y + 0.25, z, stack, [0.0, 0.18, 0.0], 40)
                    .map_err(|_| ())?
                    .is_none()
                {
                    return Err(());
                }
                *cell = None;
                changed = true;
            }
            if changed {
                ACCESSORIES.set(host, holder, saved).map_err(|_| ())?;
            }
            Ok::<(), ()>(())
        });
    }

    fn client_tick_post(&self, host: &mut dyn ClientHost, _: &mut ClientTickPostEvent) {
        let player = host.local_player();
        let mask = player
            .and_then(|p| api::enabled_slots(host, p))
            .unwrap_or(0);
        CLIENT_MASK.store(mask, Relaxed);
        inline::tick(host, player, mask);
        if OPEN_REQUESTED.swap(false, Relaxed) && mask != 0 {
            let _ = host.send_chat("/curios");
        }
    }

    fn screen_exclusion_areas(
        &self,
        host: &dyn ClientHost,
        event: &mut ScreenExclusionAreasEvent<'_>,
    ) {
        inline::exclusion(host, event, CLIENT_MASK.load(Relaxed));
    }

    fn screen_render_background(
        &self,
        host: &dyn ClientHost,
        event: &mut ScreenRenderBackgroundEvent<'_>,
    ) {
        if let Some(bounds) = button(host, event.screen) {
            let texture = if contains(bounds, event.screen.mouse) {
                "button_highlighted"
            } else {
                "button"
            };
            event.draw.sprite(
                &format!("curios_horizon:gui/sprites/curios/{texture}"),
                [0.0, 0.0, 10.0, 10.0],
                bounds,
                None,
            );
        }
    }

    fn screen_render_foreground(
        &self,
        host: &dyn ClientHost,
        event: &mut ScreenRenderForegroundEvent<'_>,
    ) {
        let mask = CLIENT_MASK.load(Relaxed);
        if let Some(rect) = inline::panel(host, event.screen, mask) {
            inline::draw(event.draw, rect, mask, event.screen.mouse);
        } else {
            submenu_empty_slots(host, event.screen, |slot, bounds| {
                event.draw.sprite(
                    "curios_horizon:gui/sprites/curios/inventory",
                    [7.0, 7.0, 16.0, 16.0],
                    bounds,
                    None,
                );
                inline::draw_icon(event.draw, slot, bounds);
            });
        }
    }

    fn render_tooltip_gather_components(
        &self,
        _: &dyn ClientHost,
        event: &mut RenderTooltipGatherComponentsEvent<'_>,
    ) -> Flow {
        if let Some(width) = INLINE_TOOLTIP_WIDTH.get()
            && (event.max_width < 0 || event.max_width > width)
        {
            event.max_width = width;
        }
        Flow::Continue
    }

    fn screen_render_post(&self, host: &dyn ClientHost, event: &mut ScreenRenderPostEvent<'_>) {
        let mask = CLIENT_MASK.load(Relaxed);
        let mouse = event.screen.mouse;
        if let Some(rect) = inline::panel(host, event.screen, mask) {
            inline::empty_tooltip(event.draw, rect, mask, mouse);
        } else if let Some(bounds) = button(host, event.screen) {
            if contains(bounds, mouse) {
                let _ = event
                    .draw
                    .gui_tooltip(&[Text::literal("Accessories")], mouse);
            }
        } else {
            submenu_empty_slots(host, event.screen, |slot, bounds| {
                if contains(bounds, mouse) {
                    let _ = event.draw.gui_tooltip(&[inline::slot_title(slot)], mouse);
                }
            });
        }
    }

    fn screen_mouse_button_pressed_pre(
        &self,
        host: &dyn ClientHost,
        event: &mut ScreenMouseButtonPressedPreEvent<'_>,
    ) -> Flow {
        if event.button == 0
            && button(host, event.screen).is_some_and(|bounds| contains(bounds, event.screen.mouse))
        {
            OPEN_REQUESTED.store(true, Relaxed);
            return Flow::Cancel;
        }
        inline::press(host, event, CLIENT_MASK.load(Relaxed))
    }

    fn screen_mouse_button_released_pre(
        &self,
        _: &dyn ClientHost,
        event: &mut ScreenMouseButtonReleasedPreEvent<'_>,
    ) -> Flow {
        inline::release(event.button)
    }
}

/// What a creative player dropped in the last second, put back at their feet to be picked up at
/// once: the creative screen drops the held item when its panel is clicked.
fn hand_back_dropped(host: &mut dyn ServerHost, player: PlayerRef) {
    let me = player.entity();
    let (Some(at), Some(level)) = (me.position(host), me.level(host)) else { return };
    let r = 4.0;
    let near = level.entities_in(host, [at[0] - r, at[1] - r, at[2] - r], [at[0] + r, at[1] + r, at[2] + r]).unwrap_or_default();
    for e in near {
        let Some(item) = host.item_entity(e) else { continue };
        let fresh = item.age(host).is_some_and(|a| (0..=20).contains(&a));
        let mine = item.owner(host).is_none_or(|o| o.id() == me.id());
        if fresh && mine {
            let _ = item.set_no_pickup_delay(host);
            let _ = e.teleport_to(host, at, None);
        }
    }
}

fn button(host: &dyn ClientHost, screen: &ScreenView<'_>) -> Option<[f32; 4]> {
    (CLIENT_MASK.load(Relaxed) != 0 && inline::inventory(screen) && !inline::enabled(host))
        .then(|| [screen.rect[0] + 77.0, screen.rect[1] + 8.0, 10.0, 10.0])
}

fn submenu_empty_slots(
    host: &dyn ClientHost,
    screen: &ScreenView<'_>,
    mut visit: impl FnMut(Slot, [f32; 4]),
) {
    if !screen.menu.is_some_and(|id| id.starts_with(menu::PREFIX)) {
        return;
    }
    let Some(data) = host
        .screen_extra_data()
        .and_then(|bytes| <[u8; 2]>::try_from(bytes).ok())
    else {
        return;
    };
    let Some(menu) = host.local_player().and_then(|p| p.container_menu(host)) else {
        return;
    };
    let [x, y, _, _] = screen.rect;
    for (i, slot) in menu::slots(u16::from_le_bytes(data)).enumerate() {
        if matches!(menu.slot(host, i), Some(None)) {
            let [sx, sy] = submenu_cell(i);
            visit(slot, [x + sx, y + sy, 16.0, 16.0]);
        }
    }
}

fn contains([x, y, w, h]: [f32; 4], [mx, my]: [f32; 2]) -> bool {
    (x..x + w).contains(&mx) && (y..y + h).contains(&my)
}

struct SlotRules;

impl MenuPart for SlotRules {
    fn menu_subscribed(&self) -> &'static [Option<HookId>] {
        &[mod_api::hook_ids::menu_slot_rules]
    }

    fn menu_slot_rules(&self, host: &dyn Host, event: &mut MenuSlotRulesEvent<'_>) {
        if event.container != MenuContainer::Main {
            return;
        }
        event.max_stack = 1;
        let mask = event
            .context
            .player
            .and_then(menu::session_mask)
            .unwrap_or_else(|| CLIENT_MASK.load(Relaxed));
        if let Some(slot) = menu::slots(mask).nth(event.slot) {
            // The server's attachment-backed handler enforces the same rule for every write.
            event.may_place &= api::accepts(host, slot, event.stack);
        }
    }
}

/// Where the Accessories screen's slot `i` is: rows of nine.
fn submenu_cell(i: usize) -> [f32; 2] {
    [8.0 + 18.0 * (i % 9) as f32, 18.0 + 18.0 * (i / 9) as f32]
}

pub fn screen_layout(menu_id: &str) -> Option<Screen> {
    let count = menu_id.strip_prefix(menu::PREFIX)?.parse::<usize>().ok()?;
    if !(1..=Slot::ALL.len()).contains(&count) {
        return None;
    }
    let more_rows = 18.0 * ((count - 1) / 9) as f32;
    Some(Screen {
        width: 176.0,
        height: 132.0 + more_rows,
        inventory_x: 8.0,
        inventory_y: 50.0 + more_rows,
        slots: (0..count).map(|i| Some(submenu_cell(i))).collect(),
        ..Screen::default()
    })
}

pub fn inline_hovered_stack(host: &dyn ClientHost, screen: &ScreenView<'_>) -> Option<ItemStack> {
    inline::hovered_stack(host, screen, CLIENT_MASK.load(Relaxed))
}

thread_local! {
    static INLINE_TOOLTIP_WIDTH: Cell<Option<i32>> = const { Cell::new(None) };
}

pub struct InlineTooltipWidth(Option<i32>);

impl InlineTooltipWidth {
    pub fn limit(width: i32) -> Self {
        Self(INLINE_TOOLTIP_WIDTH.replace(Some(width)))
    }
}

impl Drop for InlineTooltipWidth {
    fn drop(&mut self) {
        INLINE_TOOLTIP_WIDTH.set(self.0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn configs_from_before_the_new_slots_still_read() {
        assert_eq!(parse_slots(CONFIG), Some(ALL_SLOTS));
        let old = "[slots]\nhead = false\ncharm = true\n";
        assert_eq!(parse_slots(old), Some(ALL_SLOTS & !(1 << Slot::Head as u8)));
        let off = "[slots]\nheart = false\nback_2 = false\n";
        assert_eq!(parse_slots(off), Some(511));
    }

    #[test]
    fn the_screen_has_rows_of_nine() {
        let nine = screen_layout("curios_horizon:accessories_9").unwrap();
        assert_eq!((nine.height, nine.inventory_y), (132.0, 50.0));
        let all = screen_layout("curios_horizon:accessories_11").unwrap();
        assert_eq!((all.height, all.inventory_y, all.slots.len()), (150.0, 68.0, 11));
        assert_eq!(all.slots[8], Some([152.0, 18.0]));
        assert_eq!(all.slots[10], Some([26.0, 36.0]));
        assert!(screen_layout("curios_horizon:accessories_12").is_none());
    }
}
