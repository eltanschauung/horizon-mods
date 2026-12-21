//! The VEXP Converter: makes Virtual Experience (`vexp.rs`) from power, 500,000 FE a level, or
//! from a max point and a power item a level.
//!
//! Its screen says where the levels go: a heart, that of whoever pressed Heart last (or first
//! opened it), or a storage. There is no storage yet, so set to that it only waits; it also waits
//! while its player is away. What it has been given stays in it meanwhile.

use std::sync::Mutex;

use mod_api::{
    BlockEntityPart, BlockEntityTickEvent, BlockEntityTicksEvent, BlockPart, ClientHost, Compound, Host, ModContainer,
    ModEnergyBuffer, Screen, ScreenDrawEvent, ScreenEvent, ServerHost, Tag,
};

use crate::gui_kit::{self, Gui, Progress, Slot};
use crate::machines::fe;
use crate::vexp;

pub const CONVERTER: &str = "kappa_tech:vexp_converter";
/// Its menu type (`data/kappa_tech/horizon/menu/vexp_converter.json`).
pub const MENU: &str = "kappa_tech:vexp_converter";
/// The FE a level costs.
pub const FE_PER_LEVEL: u32 = 500_000;
/// It holds the next level's power too.
pub const CAPACITY: u32 = FE_PER_LEVEL * 2;
/// The ticks a max point and a power item take.
pub const TICKS: u32 = 100;

pub const SLOT_POINT: usize = 0;
pub const SLOT_POWER: usize = 1;
/// Max points: Arcadian Dream's, and Touhou Items' Max Doll Point.
const POINTS: [&str; 2] = ["arcadiandream:max_point_item", "thkaguyamod:max_doll_point"];
/// Power items: Arcadian Dream's and Touhou Items'.
const POWERS: [&str; 2] = ["arcadiandream:power_item", "thkaguyamod:small_power_item"];

const ENERGY: &str = "energy";
const PROGRESS: &str = "progress";
const STORAGE: &str = "to_storage";
const OWNER: &str = "owner";

/// What it keeps besides its slots.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct State {
    pub energy: u32,
    pub progress: u32,
    /// To a storage, rather than a heart.
    pub storage: bool,
    /// Whose heart.
    pub owner: Option<u128>,
}

/// What a tick made, and whether from a pair of its items.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Step {
    pub levels: u32,
    pub took_pair: bool,
}

/// Whether the two slots hold a max point and a power item.
pub fn pair(point: Option<&str>, power: Option<&str>) -> bool {
    point.is_some_and(|i| POINTS.contains(&i)) && power.is_some_and(|i| POWERS.contains(&i))
}

/// One tick. `open` is whether what it makes has somewhere to go.
pub fn tick(s: &mut State, pair: bool, open: bool) -> Step {
    let mut step = Step::default();
    if !pair {
        s.progress = 0;
    }
    if !open {
        return step;
    }
    if s.energy >= FE_PER_LEVEL {
        s.energy -= FE_PER_LEVEL;
        step.levels += 1;
    }
    if pair {
        s.progress += 1;
        if s.progress >= TICKS {
            s.progress = 0;
            step.levels += 1;
            step.took_pair = true;
        }
    }
    step
}

/// What a player did at a converter.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Act {
    Open,
    Heart,
    Storage,
}

/// What players did at converters, for each to see to on its next tick: who, where, and what.
static ACTS: Mutex<Vec<(u128, [i32; 3], Act)>> = Mutex::new(Vec::new());

fn tell(player: u128, pos: [i32; 3], act: Act) {
    if let Ok(mut acts) = ACTS.lock() {
        if acts.len() >= 64 {
            acts.remove(0);
        }
        acts.push((player, pos, act));
    }
}

fn apply(s: &mut State, player: u128, act: Act) {
    match act {
        Act::Open => {
            s.owner.get_or_insert(player);
        }
        Act::Heart => {
            s.storage = false;
            s.owner = Some(player);
        }
        Act::Storage => s.storage = true,
    }
}

pub fn buffer() -> ModEnergyBuffer {
    ModEnergyBuffer { facing: None,
        capacity: CAPACITY as i32,
        max_insert: CAPACITY as i32,
        max_extract: 0,
        insert_faces: [true; 6],
        extract_faces: [false; 6],
    }
}

/// Max points from the top, power items from the sides and below.
pub fn container() -> ModContainer {
    let side = vec![SLOT_POWER];
    ModContainer { facing: None,
        slots: 2,
        faces: [side.clone(), vec![SLOT_POINT], side.clone(), side.clone(), side.clone(), side],
        inputs: vec![SLOT_POINT, SLOT_POWER],
        outputs: vec![],
        menu: Some(MENU.to_owned()),
    }
}

fn int(nbt: &Compound, k: &'static str) -> i32 {
    match nbt.get(&k.into()) {
        Some(Tag::Int(v)) => *v,
        Some(Tag::Byte(v)) => i32::from(*v),
        _ => 0,
    }
}

pub fn state_of(nbt: &Compound) -> State {
    State {
        energy: crate::cell::energy_in(nbt).min(CAPACITY),
        progress: int(nbt, PROGRESS).max(0) as u32,
        storage: int(nbt, STORAGE) != 0,
        owner: crate::cell::text_in(nbt, OWNER).and_then(|t| u128::from_str_radix(&t, 16).ok()),
    }
}

fn write_state(nbt: &mut Compound, s: &State) {
    nbt.insert(ENERGY.into(), Tag::Int(s.energy as i32));
    nbt.insert(PROGRESS.into(), Tag::Int(s.progress as i32));
    nbt.insert(STORAGE.into(), Tag::Int(i32::from(s.storage)));
    if let Some(owner) = s.owner {
        nbt.insert(OWNER.into(), Tag::String(format!("{owner:032x}").as_str().into()));
    }
}

/// What its screen shows.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Shown {
    energy: u32,
    progress: u32,
    storage: bool,
    /// Its player is not here.
    away: bool,
}

/// Its screen's numbers, each in 16 bits: energy (low, high), progress, where to and if away.
fn data_of(s: &State, away: bool) -> Vec<i32> {
    let flags = i32::from(s.storage) | i32::from(away) << 1;
    vec![(s.energy & 0xFFFF) as i32, (s.energy >> 16) as i32, s.progress as i32, flags]
}

fn read_data(data: &[i32]) -> Option<Shown> {
    let [lo, hi, progress, flags] = data else { return None };
    let u = |v: i32| (v as u32) & 0xFFFF;
    Some(Shown { energy: u(*lo) | (u(*hi) << 16), progress: u(*progress), storage: flags & 1 != 0, away: flags & 2 != 0 })
}

/// A right-click opens its screen (unless the player sneaks with something in hand, to place it).
/// `None` when it is not a converter.
pub fn click_block(host: &mut dyn ServerHost, click: &mod_api::BlockClick<'_>) -> Option<()> {
    let player = host.player(click.player)?;
    let level = player.level(host)?;
    if level.block(host, click.pos)?.id(host) != CONVERTER {
        return None;
    }
    if player.is_secondary_use_active(host) == Some(true) && click.stack.is_some() {
        return None;
    }
    if crate::fresh_click(click.player) {
        tell(click.player, click.pos, Act::Open);
        let entity = host.block_entity(level, click.pos)?;
        let _ = player.open_menu(host, entity);
    }
    Some(())
}

const ENERGY_BAR: [f32; 4] = [164.0, 15.0, 6.0, 54.0];
const ARROW: [f32; 4] = [34.0, 37.0, 32.0, 8.0];
const READOUT: [f32; 4] = [70.0, 15.0, 88.0, 32.0];
const TO_HEART: [f32; 4] = [70.0, 52.0, 43.0, 15.0];
const TO_STORAGE: [f32; 4] = [115.0, 52.0, 43.0, 15.0];
const POINT_AT: [f32; 2] = [12.0, 20.0];
const POWER_AT: [f32; 2] = [12.0, 46.0];

pub struct ConverterPart;

#[mod_api::horizon_part]
impl BlockPart for ConverterPart {}

#[mod_api::horizon_part]
impl BlockEntityPart for ConverterPart {
    fn block_entity_ticks(&self, _: &dyn Host, event: &mut BlockEntityTicksEvent<'_>) {
        if event.block == CONVERTER {
            event.ticks = true;
        }
    }

    fn block_entity_tick(&self, host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent<'_>) {
        let slot = |i: usize| event.entity.items.get(i).cloned().flatten();
        let (point, power) = (slot(SLOT_POINT), slot(SLOT_POWER));
        let id = |s: &Option<mod_api::ItemStack>| s.as_ref().map(|s| s.item().id(&*host));
        let pair = pair(id(&point).as_deref(), id(&power).as_deref());
        let before = state_of(&event.entity.nbt);
        let mut s = before;
        if let Ok(mut acts) = ACTS.lock() {
            acts.retain(|(player, pos, act)| {
                let mine = *pos == event.pos;
                if mine {
                    apply(&mut s, *player, *act);
                }
                !mine
            });
        }
        let away = s.owner.is_none_or(|o| host.player(o).is_none());
        let idle = s;
        let open = !s.storage && !away;
        let mut step = tick(&mut s, pair, open);
        if step.levels > 0 && !s.owner.is_some_and(|o| vexp::give(host, o, step.levels)) {
            // They could not be given: nothing is spent, to try again.
            s = idle;
            step = Step::default();
        }
        let data = data_of(&s, away);
        if s == before && event.entity.data == data {
            *event.reply = mod_api::BlockEntityTickReply::Unchanged;
            return;
        }
        let entity = &mut *event.entity;
        if step.took_pair {
            entity.items[SLOT_POINT] = point.and_then(|st| st.shrink(1));
            entity.items[SLOT_POWER] = power.and_then(|st| st.shrink(1));
        }
        write_state(&mut entity.nbt, &s);
        entity.data = data;
    }

    fn menu_button(&self, _: &mut dyn ServerHost, event: &mut mod_api::MenuButtonEvent<'_>) {
        let act = match event.context.id {
            0 => Act::Heart,
            1 => Act::Storage,
            _ => return,
        };
        tell(event.context.player, event.context.pos, act);
    }

    fn screen_click(&self, _: &dyn ClientHost, event: &mut mod_api::ScreenClickEvent<'_>) -> Option<i32> {
        if event.right {
            None
        } else if gui_kit::over(event.at, TO_HEART) {
            Some(0)
        } else if gui_kit::over(event.at, TO_STORAGE) {
            Some(1)
        } else {
            None
        }
    }

    fn screen(&self, _: &dyn Host, event: &mut ScreenEvent<'_>) -> Option<Screen> {
        (event.block == CONVERTER).then(|| Screen { armor_x: 0., armor_y: 0., offhand_x: 0., offhand_y: 0.,
            width: 176.0,
            height: 166.0,
            slots: vec![Some(mod_api::ScreenSlot { position: POINT_AT, no_item_icon: None }), Some(mod_api::ScreenSlot { position: POWER_AT, no_item_icon: None })],
            inventory_y: 84.0,
            inventory_x: 8.0,
            own_labels: true,
            own_background: true,
            recipe_book: None,
            recipe_book_toggle: None,
        })
    }

    fn screen_draw(&self, _: &dyn ClientHost, event: &mut ScreenDrawEvent<'_>) {
        if event.block != CONVERTER {
            return;
        }
        let s = read_data(event.data).unwrap_or_default();
        let mut gui = Gui::new(&mut *event.draw, event.origin);
        gui.panel(176.0, 166.0);
        gui.title("VEXP Converter", 176.0);
        gui.label("Inventory", 8.0, 72.0);
        gui.inventory_slots(8.0, 84.0);
        gui.slot(Slot::Input, POINT_AT[0], POINT_AT[1]);
        gui.slot(Slot::Input, POWER_AT[0], POWER_AT[1]);
        gui.progress(Progress::Right, ARROW[0], ARROW[1], s.progress.min(TICKS) as f32 / TICKS as f32, None);
        gui.inner_screen(READOUT[0], READOUT[1], READOUT[2], READOUT[3]);
        let next = s.energy.min(FE_PER_LEVEL) / (FE_PER_LEVEL / 100);
        gui.screen_text(&format!("Next: {next}%"), READOUT[0] + 4.0, READOUT[1] + 5.0);
        let line = match (s.storage, s.away) {
            (true, _) => "No storage yet",
            (false, true) => "Heart is away",
            (false, false) => "To a heart",
        };
        gui.screen_text(line, READOUT[0] + 4.0, READOUT[1] + 18.0);
        // The one chosen is lit, as the readout is; the other is a raised button.
        for (rect, name, on) in [(TO_HEART, "Heart", !s.storage), (TO_STORAGE, "Storage", s.storage)] {
            if on {
                gui.inner_screen(rect[0], rect[1], rect[2], rect[3]);
                gui.screen_text(name, rect[0] + 3.0, rect[1] + 4.0);
            } else {
                gui.panel_at(rect[0], rect[1], rect[2], rect[3]);
                gui.label(name, rect[0] + 3.0, rect[1] + 4.0);
            }
        }
        gui.power_bar(ENERGY_BAR[0], ENERGY_BAR[1], 52.0, s.energy.min(CAPACITY) as f32 / CAPACITY as f32);
        gui.tab("energy_info", -26.0, 6.0);
    }

    fn screen_tooltip(&self, _: &dyn ClientHost, event: &mut mod_api::ScreenTooltipEvent<'_>) {
        if event.block != CONVERTER {
            return;
        }
        let s = read_data(event.data).unwrap_or_default();
        let over = |r| gui_kit::over(event.at, r);
        if over(ENERGY_BAR) {
            event.lines.extend(gui_kit::power_lines(u64::from(s.energy), u64::from(CAPACITY)));
        } else if over(ARROW) {
            event.lines.push("§7A max point (above) and a power item (below) make 1 VEXP".to_owned());
        } else if over(TO_HEART) {
            event.lines.push("§9Heart".to_owned());
            event.lines.push("§7Into the heart of whoever pressed this last".to_owned());
        } else if over(TO_STORAGE) {
            event.lines.push("§9Storage".to_owned());
            event.lines.push("§7There is no VEXP storage yet: it waits".to_owned());
        } else if over([-26.0, 6.0, 26.0, 26.0]) {
            event.lines.push("§9VEXP Converter".to_owned());
            event.lines.push(format!("§7{} FE makes 1 VEXP", fe(FE_PER_LEVEL)));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn half_a_million_fe_makes_a_level() {
        let mut s = State { energy: FE_PER_LEVEL - 1, ..State::default() };
        assert_eq!(tick(&mut s, false, true), Step::default());
        s.energy += 1;
        assert_eq!(tick(&mut s, false, true), Step { levels: 1, took_pair: false });
        assert_eq!(s.energy, 0);
    }

    #[test]
    fn a_max_point_and_a_power_item_make_one() {
        assert!(pair(Some(POINTS[0]), Some(POWERS[1])));
        assert!(!pair(Some(POINTS[0]), None));
        assert!(!pair(Some(POWERS[0]), Some(POINTS[0])));
        let mut s = State::default();
        for _ in 1..TICKS {
            assert_eq!(tick(&mut s, true, true), Step::default());
        }
        assert_eq!(tick(&mut s, true, true), Step { levels: 1, took_pair: true });
        assert_eq!(s.progress, 0);
        // An item taken out half way starts it over.
        tick(&mut s, true, true);
        tick(&mut s, false, true);
        assert_eq!(s.progress, 0);
    }

    #[test]
    fn it_keeps_what_it_has_while_there_is_nowhere_to_send_it() {
        let full = State { energy: CAPACITY, progress: 50, ..State::default() };
        let mut s = full;
        assert_eq!(tick(&mut s, true, false), Step::default());
        assert_eq!(s, full);
    }

    #[test]
    fn the_buttons_choose_where_it_goes() {
        let mut s = State::default();
        apply(&mut s, 1, Act::Open);
        assert_eq!((s.owner, s.storage), (Some(1), false));
        // Only looking does not take it from them, and neither does Storage.
        apply(&mut s, 2, Act::Open);
        apply(&mut s, 2, Act::Storage);
        assert_eq!((s.owner, s.storage), (Some(1), true));
        apply(&mut s, 2, Act::Heart);
        assert_eq!((s.owner, s.storage), (Some(2), false));
    }

    #[test]
    fn its_state_is_kept_and_its_screen_numbers_cross() {
        let s = State { energy: 987_654, progress: 42, storage: true, owner: Some(0xABC) };
        let mut nbt = Compound::new();
        write_state(&mut nbt, &s);
        assert_eq!(state_of(&nbt), s);
        assert_eq!(state_of(&Compound::new()), State::default());
        let data = data_of(&s, true);
        assert!(data.iter().all(|d| (0..=0xFFFF).contains(d)));
        assert_eq!(read_data(&data), Some(Shown { energy: 987_654, progress: 42, storage: true, away: true }));
    }
}
