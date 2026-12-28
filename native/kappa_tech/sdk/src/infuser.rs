//! The Metallurgic Infuser, after Mekanism's: an infuse item (a diamond, a diamond block) fills
//! its infuse buffer, and an item in its input with enough of the right infuse and power is
//! infused into its output over 200 ticks, 20 FE a tick (Mekanism's 50 J/t).
//!
//! - Upgraded Kappa Alloy: a Kappa Alloy (crafted from iron and gold) and 20 mB of diamond
//!   infuse, as Mekanism's Reinforced Alloy takes.
//! - Giga Kappa Alloy: an Upgraded Kappa Alloy and 80 mB of diamond infuse. Fairy Milk and Bloom Nectar are not infuse:
//!   they go in the Kappa Boiler, for power.
//!
//! Its power is the game's own, so pipes, cells and boilers reach it, and its slots are a
//! container: the infuse slot from the top, the input from the sides, the output from below.

use mod_api::{
    BlockEntityPart, BlockEntityTickEvent, BlockEntityTicksEvent, BlockPart, ClientHost, Compound, Host, ItemStack,
    ModContainer, ModEnergyBuffer, Screen, ScreenDrawEvent, ScreenEvent, ServerHost, Tag,
};

use crate::machines::fe;

pub const INFUSER: &str = "kappa_tech:metallurgic_infuser";
pub const KAPPA_ALLOY: &str = "kappa_tech:kappa_alloy";
pub const UPGRADED_ALLOY: &str = "kappa_tech:upgraded_kappa_alloy";
pub const GIGA_ALLOY: &str = crate::machines::GIGA_ALLOY;
/// Its menu type (`data/kappa_tech/horizon/menu/metallurgic_infuser.json`).
pub const MENU: &str = "kappa_tech:metallurgic_infuser";
/// Mekanism's infuser holds 20,000 J.
pub const CAPACITY: u32 = 8_000;
/// And uses 50 J a tick.
pub const USAGE: u32 = 20;
/// And takes 200 ticks an item.
pub const TICKS: u32 = 200;
/// The most infuse it holds, in mB.
pub const INFUSE_MAX: u32 = 1_000;
const STACK_MAX: u32 = 64;

pub const SLOT_INFUSE: usize = 0;
pub const SLOT_INPUT: usize = 1;
pub const SLOT_OUTPUT: usize = 2;

const INFUSE: &str = "infuse";
const INFUSED: &str = "infused";
const PROGRESS: &str = "progress";
const KAPPA: &str = "kappa";

/// Infusers a player just opened, and whether that player is a kappa: the next tick keeps it.
static TENDED: std::sync::LazyLock<std::sync::Mutex<Vec<([i32; 3], bool)>>> = std::sync::LazyLock::new(Default::default);

/// What a recipe asks of an infuser a kappa tends (Nitori): half the infuse, rounded up.
pub fn infuse_for(amount: u32, kappa: bool) -> u32 {
    if kappa { amount.div_ceil(2) } else { amount }
}

/// The FE a tick costs: a quarter less when a kappa tends it.
pub fn usage_for(kappa: bool) -> u32 {
    if kappa { USAGE * 3 / 4 } else { USAGE }
}
const ENERGY: &str = "energy";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Infuse {
    Diamond,
}

impl Infuse {
    fn code(self) -> i32 {
        match self {
            Self::Diamond => 2,
        }
    }

    fn from_code(code: i32) -> Option<Self> {
        match code {
            2 => Some(Self::Diamond),
            _ => None,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Diamond => "Diamond",
        }
    }

    fn colour(self) -> u32 {
        match self {
            Self::Diamond => 0xFF6C_E5E0,
        }
    }
}

/// The infuse an item gives, and how much.
pub fn infuse_of(item: &str) -> Option<(Infuse, u32)> {
    match item {
        "minecraft:diamond" => Some((Infuse::Diamond, 10)),
        "minecraft:diamond_block" => Some((Infuse::Diamond, 90)),
        _ => None,
    }
}

pub struct Recipe {
    pub input: &'static str,
    pub infuse: Infuse,
    pub amount: u32,
    pub output: &'static str,
}

pub const RECIPES: &[Recipe] = &[
    Recipe { input: KAPPA_ALLOY, infuse: Infuse::Diamond, amount: 20, output: UPGRADED_ALLOY },
    Recipe { input: UPGRADED_ALLOY, infuse: Infuse::Diamond, amount: 80, output: GIGA_ALLOY },
];

/// What it keeps besides its slots.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct State {
    pub energy: u32,
    pub infuse: Option<Infuse>,
    pub amount: u32,
    pub progress: u32,
    /// Last opened by a kappa.
    pub kappa: bool,
}

/// What a tick did to its slots.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Step {
    pub took_infuse_item: bool,
    pub made: Option<&'static str>,
}

/// One tick: the infuse slot empties into the buffer while it fits (one item a tick), and the
/// input is worked while there is power, infuse and room in the output.
pub fn tick(s: &mut State, infuse_item: Option<&str>, input: Option<&str>, output: Option<(&str, u32)>) -> Step {
    let mut step = Step::default();
    if let Some((kind, n)) = infuse_item.and_then(infuse_of)
        && s.infuse.is_none_or(|k| k == kind)
        && s.amount + n <= INFUSE_MAX
    {
        s.infuse = Some(kind);
        s.amount += n;
        step.took_infuse_item = true;
    }
    let recipe = input.and_then(|i| RECIPES.iter().find(|r| r.input == i && Some(r.infuse) == s.infuse));
    let need = |r: &Recipe| infuse_for(r.amount, s.kappa);
    let usage = usage_for(s.kappa);
    let Some(r) = recipe.filter(|r| s.amount >= need(r)) else {
        s.progress = 0;
        return step;
    };
    let fits = match output {
        None => true,
        Some((id, n)) => id == r.output && n < STACK_MAX,
    };
    if !fits || s.energy < usage {
        return step;
    }
    s.energy -= usage;
    s.progress += 1;
    if s.progress >= TICKS {
        s.progress = 0;
        s.amount -= need(r);
        if s.amount == 0 {
            s.infuse = None;
        }
        step.made = Some(r.output);
    }
    step
}

pub fn buffer() -> ModEnergyBuffer {
    ModEnergyBuffer {
        capacity: CAPACITY as i32,
        max_insert: CAPACITY as i32,
        max_extract: 0,
        insert_faces: [true; 6],
        extract_faces: [false; 6],
    }
}

/// Faces by `Direction`: down, up, north, south, west, east.
pub fn container() -> ModContainer {
    let side = vec![SLOT_INPUT, SLOT_OUTPUT];
    ModContainer {
        slots: 3,
        faces: [vec![SLOT_OUTPUT], vec![SLOT_INFUSE], side.clone(), side.clone(), side.clone(), side],
        inputs: vec![SLOT_INFUSE, SLOT_INPUT],
        outputs: vec![SLOT_OUTPUT],
        menu: Some(MENU.to_owned()),
    }
}

fn key<K: From<&'static str>>(_: &std::collections::BTreeMap<K, Tag>, k: &'static str) -> K {
    k.into()
}

fn int(nbt: &Compound, k: &'static str) -> i32 {
    match nbt.get(&key(nbt, k)) {
        Some(Tag::Int(v)) => *v,
        Some(Tag::Short(v)) => i32::from(*v),
        Some(Tag::Byte(v)) => i32::from(*v),
        Some(Tag::Long(v)) => (*v).clamp(0, i64::from(i32::MAX)) as i32,
        _ => 0,
    }
}

pub fn state_of(nbt: &Compound) -> State {
    State {
        energy: crate::cell::energy_in(nbt).min(CAPACITY),
        infuse: Infuse::from_code(int(nbt, INFUSE)),
        amount: (int(nbt, INFUSED).max(0) as u32).min(INFUSE_MAX),
        progress: int(nbt, PROGRESS).max(0) as u32,
        kappa: int(nbt, KAPPA) != 0,
    }
}

fn write_state(nbt: &mut Compound, s: &State) {
    nbt.insert(ENERGY.into(), Tag::Int(s.energy as i32));
    nbt.insert(INFUSE.into(), Tag::Int(s.infuse.map_or(0, Infuse::code)));
    nbt.insert(INFUSED.into(), Tag::Int(s.amount as i32));
    nbt.insert(PROGRESS.into(), Tag::Int(s.progress as i32));
    nbt.insert(KAPPA.into(), Tag::Int(i32::from(s.kappa)));
}

/// Its screen's numbers, each in 16 bits: energy (low, high), infuse, amount, progress.
pub fn data_of(s: &State) -> Vec<i32> {
    vec![
        (s.energy & 0xFFFF) as i32,
        (s.energy >> 16) as i32,
        s.infuse.map_or(0, Infuse::code),
        s.amount as i32,
        s.progress as i32,
    ]
}

pub fn read_data(data: &[i32]) -> Option<State> {
    let [lo, hi, infuse, amount, progress] = data else { return None };
    let u = |v: i32| (v as u32) & 0xFFFF;
    Some(State {
        energy: u(*lo) | (u(*hi) << 16),
        infuse: Infuse::from_code(*infuse),
        amount: u(*amount),
        progress: u(*progress),
        kappa: false,
    })
}

/// A right-click on the infuser opens its screen (unless the player sneaks with something in
/// hand, to place it). `None` when it is not the infuser.
pub fn click_block(host: &mut dyn ServerHost, click: &mod_api::BlockClick<'_>) -> Option<()> {
    let player = host.player(click.player)?;
    let level = player.level(host)?;
    if level.block(host, click.pos)?.id(host) != INFUSER {
        return None;
    }
    if player.is_secondary_use_active(host) == Some(true) && click.stack.is_some() {
        return None;
    }
    if crate::fresh_click(click.player) {
        let kappa = crate::hearts::is_kappa(click.player);
        if let Ok(mut t) = TENDED.lock() {
            t.retain(|(p, _)| *p != click.pos);
            t.push((click.pos, kappa));
        }
        let entity = host.block_entity(level, click.pos)?;
        crate::ensure_slots(host, entity, container().slots);
        crate::terminal::opened_by_hand(host, click.player);
        let _ = player.open_menu(host, entity);
    }
    Some(())
}

fn stack_of(host: &dyn Host, id: &str) -> Option<ItemStack> {
    ItemStack::new(host.item_key(&mod_api::Identifier::parse(id).ok()?)?, 1)
}

pub struct InfuserPart;

#[mod_api::horizon_part]
impl BlockPart for InfuserPart {}

#[mod_api::horizon_part]
impl BlockEntityPart for InfuserPart {
    fn block_entity_ticks(&self, _: &dyn Host, event: &mut BlockEntityTicksEvent<'_>) {
        if event.block == INFUSER {
            event.ticks = true;
        }
    }

    fn block_entity_tick(&self, host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent<'_>) {
        let host: &dyn Host = host;
        let slot = |i: usize| event.entity.items.get(i).cloned().flatten();
        let (infuse_stack, input_stack, output_stack) = (slot(SLOT_INFUSE), slot(SLOT_INPUT), slot(SLOT_OUTPUT));
        let id = |s: &Option<ItemStack>| s.as_ref().map(|s| s.item().id(host));
        let (infuse_item, input) = (id(&infuse_stack), id(&input_stack));
        let output = output_stack.as_ref().map(|s| (s.item().id(host), s.count()));
        let before = state_of(&event.entity.nbt);
        let mut s = before;
        if let Some(kappa) = TENDED.lock().ok().and_then(|mut t| {
            let i = t.iter().position(|(p, _)| *p == event.pos)?;
            Some(t.remove(i).1)
        }) {
            s.kappa = kappa;
        }
        let mut step = tick(&mut s, infuse_item.as_deref(), input.as_deref(), output.as_ref().map(|(i, n)| (i.as_str(), *n)));
        let made = step.made.and_then(|out| match output_stack.clone() {
            Some(mut have) => have.set_count(have.count() + 1).ok().map(|()| have),
            None => stack_of(host, out),
        });
        if step.made.is_some() && made.is_none() {
            // The output could not be made: the tick is undone, to try again.
            s = before;
            step = Step::default();
        }
        let data = data_of(&s);
        if s == before && event.entity.data == data {
            *event.reply = mod_api::BlockEntityTickReply::Unchanged;
            return;
        }
        let entity = &mut *event.entity;
        if entity.items.len() < 3 {
            entity.items.resize(3, None);
        }
        if step.took_infuse_item {
            entity.items[SLOT_INFUSE] = infuse_stack.and_then(|st| st.shrink(1));
        }
        if let Some(out) = made {
            entity.items[SLOT_INPUT] = input_stack.and_then(|st| st.shrink(1));
            entity.items[SLOT_OUTPUT] = Some(out);
        }
        write_state(&mut entity.nbt, &s);
        entity.data = data;
    }

    fn screen(&self, _: &dyn Host, event: &mut ScreenEvent<'_>) -> Option<Screen> {
        (event.block == INFUSER).then(|| Screen {
            width: 176.0,
            height: 166.0,
            slots: vec![Some([17.0, 35.0]), Some([51.0, 43.0]), Some([109.0, 43.0])],
            inventory_y: 84.0,
            inventory_x: 8.0,
            own_labels: true,
            own_background: true,
            recipe_book: None,
            recipe_book_toggle: None,
        })
    }

    fn screen_draw(&self, _: &dyn ClientHost, event: &mut ScreenDrawEvent<'_>) {
        use crate::gui_kit::{Gui, Progress, Slot};
        if event.block != INFUSER {
            return;
        }
        let s = read_data(event.data).unwrap_or_default();
        let mut gui = Gui::new(&mut *event.draw, event.origin);
        // Mekanism's Metallurgic Infuser: infuse gauge left, power right, arrow from in to out.
        gui.panel(176.0, 166.0);
        gui.title("Metallurgic Infuser", 176.0);
        gui.label("Inventory", 8.0, 72.0);
        gui.inventory_slots(8.0, 84.0);
        gui.slot(Slot::Extra, 17.0, 35.0);
        gui.slot(Slot::Input, 51.0, 43.0);
        gui.slot(Slot::Output, 109.0, 43.0);
        let infuse_fill = s.amount.min(INFUSE_MAX) as f32 / INFUSE_MAX as f32;
        gui.bar(INFUSE_BAR[0] + 1.0, INFUSE_BAR[1] + 1.0, 4.0, 52.0, infuse_fill, s.infuse.map_or(0xFF6C_E5E0, Infuse::colour));
        gui.power_bar(ENERGY_BAR[0], ENERGY_BAR[1], 52.0, s.energy.min(CAPACITY) as f32 / CAPACITY as f32);
        gui.progress(Progress::Right, 72.0, 43.0, s.progress.min(TICKS) as f32 / TICKS as f32, None);
        gui.tab("energy_info", -26.0, 6.0);
    }

    fn screen_tooltip(&self, _: &dyn ClientHost, event: &mut mod_api::ScreenTooltipEvent<'_>) {
        if event.block != INFUSER {
            return;
        }
        let s = read_data(event.data).unwrap_or_default();
        let over = |r| crate::gui_kit::over(event.at, r);
        if over(ENERGY_BAR) {
            event.lines.extend(crate::gui_kit::power_lines(u64::from(s.energy), u64::from(CAPACITY)));
        } else if over(INFUSE_BAR) {
            let name = s.infuse.map_or("Empty", Infuse::name);
            event.lines.push(format!("§f{name}: {} / {} mB", fe(s.amount), fe(INFUSE_MAX)));
        } else if over([72.0, 43.0, 32.0, 8.0]) {
            event.lines.push(format!("§7Progress: {}%", s.progress.min(TICKS) * 100 / TICKS));
        } else if over([-26.0, 6.0, 26.0, 26.0]) {
            event.lines.push("§aMetallurgic Infuser".to_owned());
            event.lines.push(format!("§7Usage: {} FE/t", fe(USAGE)));
        }
    }
}

const INFUSE_BAR: [f32; 4] = [6.0, 15.0, 6.0, 54.0];
const ENERGY_BAR: [f32; 4] = [164.0, 15.0, 6.0, 54.0];

#[cfg(test)]
mod tests {
    use super::*;

    const IRON: &str = "minecraft:iron_ingot";

    #[test]
    fn it_works_as_mekanisms() {
        // 20,000 J, 50 J/t at 0.4 FE to the joule.
        assert_eq!((CAPACITY, USAGE), (20_000 * 2 / 5, 50 * 2 / 5));
        assert_eq!(TICKS, 200);
    }

    #[test]
    fn fairy_extracts_are_not_infuse() {
        let mut s = State { energy: CAPACITY, ..State::default() };
        for item in [crate::machines::FAIRY_MILK, crate::machines::NECTAR] {
            assert!(infuse_of(item).is_none());
            assert!(!tick(&mut s, Some(item), Some(IRON), None).took_infuse_item);
        }
        assert_eq!(s, State { energy: CAPACITY, ..State::default() });
    }

    #[test]
    fn diamonds_upgrade_kappa_alloy() {
        let mut s = State { energy: CAPACITY, ..State::default() };
        tick(&mut s, Some("minecraft:diamond"), None, None);
        // One diamond is 10 mB: not enough for the 20 an upgrade takes.
        assert_eq!(tick(&mut s, None, Some(KAPPA_ALLOY), None), Step::default());
        assert_eq!(s.progress, 0);
        tick(&mut s, Some("minecraft:diamond"), None, None);
        let mut made = None;
        for _ in 0..TICKS {
            made = tick(&mut s, None, Some(KAPPA_ALLOY), None).made.or(made);
        }
        assert_eq!(made, Some(UPGRADED_ALLOY));
        assert_eq!((s.infuse, s.amount, s.progress, s.energy), (None, 0, 0, CAPACITY - TICKS * USAGE));
        // Nothing else is infused: iron stays iron.
        s = State { energy: CAPACITY, infuse: Some(Infuse::Diamond), amount: 100, progress: 0, kappa: false };
        tick(&mut s, None, Some(IRON), None);
        assert_eq!(s.progress, 0);
    }

    #[test]
    fn it_waits_for_power_and_room_and_never_overfills() {
        let mut s = State { energy: USAGE - 1, infuse: Some(Infuse::Diamond), amount: 20, progress: 5, kappa: false };
        tick(&mut s, None, Some(KAPPA_ALLOY), None);
        assert_eq!(s.progress, 5);
        s.energy = CAPACITY;
        tick(&mut s, None, Some(KAPPA_ALLOY), Some(("minecraft:stone", 1)));
        assert_eq!(s.progress, 5);
        tick(&mut s, None, Some(KAPPA_ALLOY), Some((UPGRADED_ALLOY, 64)));
        assert_eq!(s.progress, 5);
        tick(&mut s, None, Some(KAPPA_ALLOY), Some((UPGRADED_ALLOY, 63)));
        assert_eq!(s.progress, 6);
        // A diamond block waits while it would overflow the buffer.
        s.amount = INFUSE_MAX - 50;
        assert!(!tick(&mut s, Some("minecraft:diamond_block"), None, None).took_infuse_item);
        assert!(tick(&mut s, Some("minecraft:diamond"), None, None).took_infuse_item);
    }

    #[test]
    fn a_kappa_infuses_for_half_the_diamonds_and_less_power() {
        let mut s = State { energy: CAPACITY, infuse: Some(Infuse::Diamond), amount: 10, kappa: true, ..State::default() };
        for _ in 0..TICKS - 1 {
            tick(&mut s, None, Some(KAPPA_ALLOY), None);
        }
        assert_eq!(tick(&mut s, None, Some(KAPPA_ALLOY), None).made, Some(UPGRADED_ALLOY));
        assert_eq!(s.amount, 0);
        assert_eq!(s.energy, CAPACITY - TICKS * usage_for(true));
        assert!(usage_for(true) < USAGE);
        let mut kept = Compound::new();
        write_state(&mut kept, &State { kappa: true, ..State::default() });
        assert!(state_of(&kept).kappa);
    }

    #[test]
    fn its_state_is_kept_and_its_screen_numbers_cross() {
        let s = State { energy: 7_999, infuse: Some(Infuse::Diamond), amount: 1_000, progress: 199, kappa: false };
        let mut nbt = Compound::new();
        write_state(&mut nbt, &s);
        assert_eq!(state_of(&nbt), s);
        let data = data_of(&s);
        assert!(data.iter().all(|&d| (0..=0xFFFF).contains(&d)));
        assert_eq!(read_data(&data), Some(s));
        assert_eq!(state_of(&Compound::new()), State::default());
    }
}
