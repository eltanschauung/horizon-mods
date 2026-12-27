use std::cell::{Cell, RefCell};
use std::sync::Arc;

use mod_api::*;

use crate::{
    api::{self, ACCESSORIES, Slot},
    contains, menu, server_mask,
};

pub const SETTING: &str = "inline_accessories";
const CLICK: &str = "curios_horizon:inline_click";
const ATLAS: &str = "curios_horizon:gui/sprites/curios/inventory";
const STEP: f32 = 18.0;
const WIDTH: f32 = 32.0;
const CAP: f32 = 7.0;
const RECIPE_BOOK_SIZE: [f32; 2] = [147.0, 166.0];
const RECIPE_TAB_WIDTH: f32 = 30.0;

thread_local! {
    static EQUIPPED: RefCell<[Option<ItemStack>; Slot::ALL.len()]> = Default::default();
    static CLICKS: RefCell<Vec<Click>> = const { RefCell::new(Vec::new()) };
    static PRESSED: Cell<u8> = const { Cell::new(0) };
    static EXCLUSION: Cell<Option<[f32; 4]>> = const { Cell::new(None) };
}

pub fn register(reg: &mut dyn Registrar) {
    let _ = reg.register_setting(SettingSpec::toggle(
        SETTING,
        "curios_horizon.inline_accessories",
        true,
    ));
    reg.payload_handlers()
        .registrar("1")
        .optional()
        .play_to_server(PayloadId(CLICK.into()), Arc::new(ClickHandler));
}

pub fn enabled(host: &dyn ClientHost) -> bool {
    host.setting_bool(SETTING).unwrap_or(true)
}

pub fn inventory(screen: &ScreenView<'_>) -> bool {
    (screen.id == "inventory" || creative(screen)) && screen.menu.is_none() && screen.title.is_none()
}

/// The creative screen: its held item stays on the client, so the panel's slots can't take it;
/// a click there opens the Accessories menu, and what was held is handed back there.
pub fn creative(screen: &ScreenView<'_>) -> bool {
    screen.id == "creative"
}

pub fn tick(host: &mut dyn ClientHost, player: Option<PlayerRef>, mask: u16) {
    let equipped = player.filter(|_| mask != 0).and_then(|player| {
        let items = ACCESSORIES
            .get_existing(host, Holder::Player(player.uuid()))
            .ok()??;
        Some(std::array::from_fn(|i| {
            let (item, count) = items.get(i)?.as_ref()?;
            item.to_stack(*count)
        }))
    });
    EQUIPPED.replace(equipped.unwrap_or_default());

    for click in CLICKS.take() {
        if player.is_some() && click.slot.enabled(mask) {
            let _ = host.send_payload_to_server(
                &PayloadId(CLICK.into()),
                PayloadBytes(vec![click.slot as u8, u8::from(click.quick_move)]),
            );
        }
    }
}

fn place([left, top, _, height]: [f32; 4], count: u32, occupied: &[[f32; 4]]) -> Option<[f32; 4]> {
    let panel_height = CAP * 2.0 + STEP * count as f32;
    let bottom = 2.0 * top + height;
    if bottom < panel_height {
        return None;
    }
    let y = top.min(bottom - panel_height);
    let mut x = left - WIDTH - 1.0;
    // The vanilla book takes priority. Keep the original 1px gutter against
    // the inventory or move the entire panel to the left of an occupied area.
    while x >= 0.0 {
        let next = occupied
            .iter()
            .filter_map(|&[a, b, w, h]| {
                // Anchor to the inventory. Server-only widgets and exclusions
                // from other overlays must not shift the accessory column.
                if a >= left || [w, h] != RECIPE_BOOK_SIZE {
                    return None;
                }
                let start = a - RECIPE_TAB_WIDTH;
                (x < a + w && x + WIDTH > start && y < b + h && y + panel_height > b)
                    .then_some(start - WIDTH - 1.0)
            })
            .reduce(f32::min);
        match next {
            Some(next) => x = next,
            None => return Some([x, y, WIDTH, panel_height]),
        }
    }
    None
}

pub fn exclusion(host: &dyn ClientHost, event: &mut ScreenExclusionAreasEvent<'_>, mask: u16) {
    if mask != 0 && inventory(event.screen) && enabled(host) {
        let panel = place(event.screen.rect, mask.count_ones(), event.areas);
        EXCLUSION.set(panel);
        if let Some(panel) = panel {
            event.areas.push(panel);
        }
    }
}

pub fn panel(host: &dyn ClientHost, screen: &ScreenView<'_>, mask: u16) -> Option<[f32; 4]> {
    if mask == 0 || !inventory(screen) || !enabled(host) {
        return None;
    }
    EXCLUSION.set(None);
    let occupied = host.screen_exclusion();
    // During an exclusion dispatch the hook above has already placed our panel.
    // If the host only supplies its own exclusions, use the same layout pass.
    EXCLUSION
        .get()
        .or_else(|| place(screen.rect, mask.count_ones(), &occupied))
}

fn slots(rect: [f32; 4], mask: u16) -> impl Iterator<Item = (Slot, [f32; 4])> {
    menu::slots(mask).enumerate().map(move |(index, slot)| {
        (
            slot,
            [
                rect[0] + CAP,
                rect[1] + CAP + STEP * index as f32,
                STEP,
                STEP,
            ],
        )
    })
}

pub fn draw(draw: &mut dyn DrawContext, rect: [f32; 4], mask: u16, mouse: [f32; 2]) {
    let [x, y, _, height] = rect;
    draw.sprite(ATLAS, [91.0, 0.0, WIDTH, CAP], [x, y, WIDTH, CAP], None);
    draw.sprite(
        ATLAS,
        [91.0, 159.0, WIDTH, CAP],
        [x, y + height - CAP, WIDTH, CAP],
        None,
    );
    EQUIPPED.with_borrow(|equipped| {
        for (slot, bounds @ [sx, sy, _, _]) in slots(rect, mask) {
            draw.sprite(ATLAS, [91.0, CAP, WIDTH, STEP], [x, sy, WIDTH, STEP], None);
            draw.sprite(ATLAS, [7.0, 7.0, STEP, STEP], bounds, None);
            let inner = [sx + 1.0, sy + 1.0, 16.0, 16.0];
            if let Some(stack) = &equipped[slot as usize] {
                draw.gui_draw_item_with(stack, [inner[0], inner[1]], None);
            } else {
                draw_icon(draw, slot, inner);
            }
            if contains(inner, mouse) {
                draw.fill(inner, 0x55ffffff);
            }
        }
    });
}

pub fn draw_icon(draw: &mut dyn DrawContext, slot: Slot, bounds: [f32; 4]) {
    let name = match slot {
        // The game's own empty heart.
        Slot::Heart => {
            let [x, y, _, _] = bounds;
            draw.sprite(
                "gui/sprites/hud/heart/container",
                [0.0, 0.0, 9.0, 9.0],
                [x + 3.0, y + 4.0, 9.0, 9.0],
                None,
            );
            return;
        }
        Slot::Back2 => Slot::Back.name(),
        _ => slot.name(),
    };
    draw.sprite(
        &format!("curios_horizon:gui/sprites/curios/{name}"),
        [0.0, 0.0, 16.0, 16.0],
        bounds,
        None,
    );
}

pub fn slot_title(slot: Slot) -> Text {
    let name = if slot == Slot::Back2 { Slot::Back.name() } else { slot.name() };
    Text::literal(format!("{}{}", name[..1].to_ascii_uppercase(), &name[1..]))
}

fn hovered_slot(rect: [f32; 4], mask: u16, mouse: [f32; 2]) -> Option<Slot> {
    slots(rect, mask)
        .find(|&(_, bounds)| contains(bounds, mouse))
        .map(|(slot, _)| slot)
}

pub fn hovered_stack(
    host: &dyn ClientHost,
    screen: &ScreenView<'_>,
    mask: u16,
) -> Option<ItemStack> {
    let slot = hovered_slot(panel(host, screen, mask)?, mask, screen.mouse)?;
    EQUIPPED.with_borrow(|equipped| equipped[slot as usize].clone())
}

pub fn empty_tooltip(draw: &mut dyn DrawContext, rect: [f32; 4], mask: u16, mouse: [f32; 2]) {
    if let Some(slot) = hovered_slot(rect, mask, mouse)
        && EQUIPPED.with_borrow(|equipped| equipped[slot as usize].is_none())
    {
        let _ = draw.gui_tooltip(&[slot_title(slot)], mouse);
    }
}

pub fn press(
    host: &dyn ClientHost,
    event: &ScreenMouseButtonPressedPreEvent<'_>,
    mask: u16,
) -> Flow {
    if !(0..=1).contains(&event.button) {
        return Flow::Continue;
    }
    PRESSED.update(|buttons| buttons & !(1 << event.button));
    let Some(rect) = panel(host, event.screen, mask) else {
        return Flow::Continue;
    };
    if !contains(rect, event.screen.mouse) {
        return Flow::Continue;
    }
    if creative(event.screen) {
        // The held item can't be seen or taken from here. The game drops it, whole, for a click
        // outside its window; the server hands what was just dropped back as the menu opens.
        crate::OPEN_REQUESTED.store(true, std::sync::atomic::Ordering::Relaxed);
        return Flow::Continue;
    } else if let Some((slot, _)) =
        slots(rect, mask).find(|&(_, bounds)| contains(bounds, event.screen.mouse))
    {
        CLICKS.with_borrow_mut(|clicks| {
            clicks.push(Click {
                slot,
                quick_move: event.modifiers & 1 != 0,
            })
        });
    }
    PRESSED.update(|buttons| buttons | (1 << event.button));
    Flow::Cancel
}

pub fn release(button: i32) -> Flow {
    if (0..=1).contains(&button) && PRESSED.get() & (1 << button) != 0 {
        PRESSED.update(|buttons| buttons & !(1 << button));
        Flow::Cancel
    } else {
        Flow::Continue
    }
}

struct ClickHandler;

impl IPayloadHandler for ClickHandler {
    fn handle(
        &self,
        payload: PayloadBytes,
        context: &mut dyn IPayloadContext,
    ) -> Result<(), PayloadHandleError> {
        let [slot, action @ (0 | 1)] = payload.0.as_slice() else {
            return Ok(());
        };
        if let Some(&slot) = Slot::ALL.get(usize::from(*slot)) {
            let _ = context.enqueue_work(Arc::new(Click {
                slot,
                quick_move: *action == 1,
            }));
        }
        Ok(())
    }
}

struct Click {
    slot: Slot,
    quick_move: bool,
}

impl PayloadWork for Click {
    fn run(&self, context: &mut dyn IPayloadContext) -> Result<(), String> {
        if let Ok(player) = context.player()
            && let Ok(host) = context.server_host()
            && let Some(menu) = player.container_menu(host)
            && menu.container_id(host) == Some(0)
            && matches!(
                player.game_mode(host),
                Some(GameMode::Survival | GameMode::Adventure)
            )
            && self.slot.enabled(server_mask())
        {
            let _ = host.transaction(|host, tx| self.apply(host, tx, player.uuid(), menu));
        }
        Ok(())
    }
}

impl Click {
    fn apply(
        &self,
        host: &mut dyn ServerHost,
        tx: &Transaction,
        player: u128,
        menu: MenuRef,
    ) -> Result<(), ()> {
        let index = self.slot as usize;
        let accessories = AttachedItems::new(
            &ACCESSORIES,
            Holder::Player(player),
            Slot::ALL.len(),
            1,
            |_| true,
        )
        .ok_or(())?;
        let equipped = accessories.resource(host, index);

        if self.quick_move {
            let equipped = equipped.ok_or(())?;
            // Insert into the player's inventory without ever dropping overflow.
            let inserted = (9..45).any(|slot| {
                ItemPlace::Strict(Box::new(ItemPlace::MenuSlot { menu, slot }))
                    .insert(host, tx, &equipped, 1)
                    == 1
            });
            return (inserted && accessories.extract(host, tx, index, &equipped, 1) == 1)
                .then_some(())
                .ok_or(());
        }

        let cursor = menu.cursor();
        let carried = cursor.stack(host);
        if let Some(stack) = &carried
            && (!api::accepts(host, self.slot, stack)
                || equipped
                    .as_ref()
                    .is_some_and(|item| stack.count() != 1 || item.matches(stack)))
        {
            return Err(());
        }
        if let Some(item) = &equipped
            && accessories.extract(host, tx, index, item, 1) != 1
        {
            return Err(());
        }
        if let Some(stack) = &carried {
            let item = ItemResource::of(stack);
            if cursor.extract(host, tx, &item, 1) != 1
                || accessories.insert(host, tx, index, &item, 1) != 1
            {
                return Err(());
            }
        }
        if let Some(item) = &equipped
            && cursor.insert(host, tx, item, 1) != 1
        {
            return Err(());
        }
        Ok(())
    }
}
