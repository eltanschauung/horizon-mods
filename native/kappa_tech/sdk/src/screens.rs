//! Mekanism-style screens for the Kappa machines that keep their state in the mod's store (the
//! extractor, boiler, turbine, generators and the Doll Charger). Each has a block entity of its
//! own that copies its machine's numbers into its menu's data every tick, so its screen (opened
//! by a right-click with an empty hand) shows them as they change. Each has one slot, as
//! Mekanism's do: the extractor's and boiler's take what they work on (a click with it still
//! works too), the others' charge an item that holds power (a battery, a Kappa Cell) from the
//! machine's store. The screens are drawn with Horizon GUI Kit (`gui_kit.rs`).

use mod_api::{
    BlockEntityPart, BlockEntityTickEvent, BlockEntityTicksEvent, BlockPart, ClientHost, Host, HostTransaction, ModContainer, Screen,
    ScreenDrawEvent, ScreenEvent, ScreenTooltipEvent, ServerHost,
};

use crate::gui_kit::{self, Gui, Progress, Slot};
use crate::machines::{self, Kind, Machine};

/// The numbers a machine's screen shows, each sent as two 16-bit halves (menu data is 16 bits).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Shown {
    /// The power it holds: a generator's, turbine's or boiler's made power, a charger's store.
    pub stored: u32,
    pub capacity: u32,
    /// A boiler's heat; the sides of a turbine in water; the dolls a charger looks after.
    pub extra: u32,
    /// Steam, in millibuckets.
    pub steam: u32,
    /// What a generator made last second.
    pub rate: u32,
    /// The seconds left of what it works on, and what that takes in all.
    pub left: u32,
    pub total: u32,
    /// The items waiting.
    pub queue: u32,
    /// The power a boiler heats with.
    pub heating: u32,
}

const FIELDS: usize = 9;

impl Shown {
    pub fn of(m: &Machine) -> Self {
        let extra = match m.kind {
            Kind::Boiler => m.heat,
            Kind::Turbine => m.water,
            Kind::Charger => m.charging,
            _ => 0,
        };
        let (left, total) = match (&m.working, m.kind) {
            (Some((item, left)), Kind::Extractor) => (*left, machines::extract(item).map_or(*left, |(_, s)| s)),
            (Some((item, left)), Kind::Boiler) => (*left, machines::boil(item).map_or(*left, |b| b.secs)),
            _ => (0, 0),
        };
        Self {
            stored: stored(m),
            capacity: m.kind.capacity(),
            extra,
            steam: m.steam,
            rate: m.gain_shown,
            left,
            total,
            queue: m.queue.len() as u32,
            heating: if m.kind == Kind::Boiler { m.power } else { 0 },
        }
    }

    fn values(&self) -> [u32; FIELDS] {
        [self.stored, self.capacity, self.extra, self.steam, self.rate, self.left, self.total, self.queue, self.heating]
    }

    pub fn encode(&self) -> Vec<i32> {
        self.values().iter().flat_map(|&v| [(v & 0xFFFF) as i32, (v >> 16) as i32]).collect()
    }

    pub fn decode(data: &[i32]) -> Option<Self> {
        if data.len() < FIELDS * 2 {
            return None;
        }
        let v = |i: usize| (data[2 * i] as u32 & 0xFFFF) | ((data[2 * i + 1] as u32 & 0xFFFF) << 16);
        Some(Self {
            stored: v(0),
            capacity: v(1),
            extra: v(2),
            steam: v(3),
            rate: v(4),
            left: v(5),
            total: v(6),
            queue: v(7),
            heating: v(8),
        })
    }
}

/// The power a machine holds for others: a charger's store, the made power of the rest.
fn stored(m: &Machine) -> u32 {
    match m.kind {
        Kind::Charger => m.power,
        Kind::Extractor => 0,
        _ => m.made,
    }
}

fn spend(m: &mut Machine, fe: u32) {
    match m.kind {
        Kind::Charger => m.power = m.power.saturating_sub(fe),
        _ => m.made = m.made.saturating_sub(fe),
    }
}

/// The data slots each machine's menu has (`data/kappa_tech/horizon/menu/<block>.json`).
pub const DATA_SLOTS: usize = FIELDS * 2;

/// The most a machine's slot charges an item a tick.
pub const CHARGE_RATE: u32 = 2_000;

/// A machine's one slot and its numbers.
pub fn container(kind: Kind) -> ModContainer {
    ModContainer { slots: 1, faces: Default::default(), inputs: Vec::new(), outputs: Vec::new(), menu: Some(kind.block().to_owned()) }
}

pub const KINDS: [Kind; 6] = [Kind::Extractor, Kind::Boiler, Kind::Turbine, Kind::Solar, Kind::Wind, Kind::Charger];

/// Whether `kind`'s slot takes what it works on (else it charges).
fn feeds(kind: Kind) -> bool {
    matches!(kind, Kind::Extractor | Kind::Boiler)
}

// ---- Where things are on the 176 x 166 screen ----

const SLOT: [f32; 2] = [30.0, 35.0];
const BOILER_SLOT: [f32; 2] = [30.0, 17.0];
const POWER_BAR: [f32; 4] = [164.0, 15.0, 6.0, 54.0];
const STEAM_GAUGE: [f32; 4] = [8.0, 13.0, 18.0, 60.0];
const HEAT_BAR: [f32; 4] = [32.0, 37.0, 6.0, 34.0];
const SCREEN: [f32; 4] = [56.0, 17.0, 102.0, 50.0];
const TAB: [f32; 4] = [-26.0, 6.0, 26.0, 26.0];

fn slot_of(kind: Kind) -> [f32; 2] {
    if kind == Kind::Boiler { BOILER_SLOT } else { SLOT }
}

fn fill(have: u32, max: u32) -> f32 {
    if max == 0 { 0.0 } else { have.min(max) as f32 / max as f32 }
}

fn buckets(mb: u32) -> String {
    format!("{:.1} B", mb as f32 / 1000.0)
}

/// The inner screen's lines for a machine.
fn lines(kind: Kind, s: &Shown) -> Vec<String> {
    let fe = |n: u32| gui_kit::fe(u64::from(n));
    match kind {
        Kind::Extractor => vec![
            if s.total > 0 { format!("Working: {}s", s.left) } else { "Idle".to_owned() },
            format!("Queue: {} / {}", s.queue, machines::QUEUE_MAX),
        ],
        Kind::Boiler => vec![
            if s.total > 0 { format!("Boiling: {}s", s.left) } else { "Cold".to_owned() },
            format!("Heat: {}", s.extra),
            format!("Steam: {}", buckets(s.steam)),
            format!("Queue: {}", s.queue),
        ],
        Kind::Turbine => vec![
            format!("Steam: {}", buckets(s.steam)),
            format!("Water: {} side{}", s.extra, if s.extra == 1 { "" } else { "s" }),
            format!("Stored: {}", fe(s.stored)),
        ],
        Kind::Solar | Kind::Wind => vec![
            if s.rate > 0 { format!("Out: {}/t", fe(s.rate / 20)) } else { "Idle".to_owned() },
            format!("Stored: {}", fe(s.stored)),
        ],
        Kind::Charger => vec![
            format!("Dolls: {}", s.extra),
            format!("PE: {}", s.steam),
            format!("Use: {}/s", fe(s.extra * machines::CHARGE_PER_DOLL)),
            format!("Stored: {}", fe(s.stored)),
        ],
    }
}

/// Charges `stack` from up to `have` FE: what went in, and the stack as it is after.
pub(crate) fn charge(host: &mut dyn ServerHost, stack: &mod_api::ItemStack, have: u32) -> Option<(u32, Option<mod_api::ItemStack>)> {
    host.transaction(|host, tx| {
        let place = host.scratch_stack(tx, stack.clone()).ok().flatten().ok_or(())?;
        let energy = place.capability(host, &mod_api::ITEM_ENERGY).ok_or(())?;
        let put = energy.insert(host, tx, have);
        drop(energy);
        if put == 0 {
            return Err(());
        }
        let back = host.scratch_take(tx, &place);
        Ok::<_, ()>((put, back))
    })
    .ok()
}

pub struct MachineScreenPart;

#[mod_api::horizon_part]
impl BlockPart for MachineScreenPart {}

#[mod_api::horizon_part]
impl BlockEntityPart for MachineScreenPart {
    fn block_entity_ticks(&self, _: &dyn Host, event: &mut BlockEntityTicksEvent<'_>) {
        if Kind::of_block(event.block).is_some_and(|k| KINDS.contains(&k)) {
            event.ticks = true;
        }
    }

    fn block_entity_tick(&self, host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent<'_>) {
        let Some(kind) = Kind::of_block(event.entity.id()) else { return };
        let pos = event.pos;
        // A machine works without being clicked: one the store doesn't know yet is taken in here,
        // in whichever level has it at this spot (looked for once a second at most).
        if crate::TICKS.load(std::sync::atomic::Ordering::Relaxed) % 20 == u64::from(pos[0].unsigned_abs() % 20) {
            crate::take_in(host, kind, pos);
        }
        // The machine at this spot (the store is by dimension; the same spot in two dimensions
        // with the same machine is rare, and then either shows).
        let at = |m: &Machine| m.kind == kind && m.pos == pos;
        let mut changed = false;
        if event.entity.items.is_empty() {
            event.entity.items.resize(1, None);
        }
        if let Some(stack) = event.entity.items[0].clone() {
            if feeds(kind) {
                let item = {
                    let h: &dyn Host = host;
                    match crate::jars::jar_fairies(h, &stack) {
                        Some((fairy, count)) => crate::fairies::jar_code(fairy, count),
                        None => stack.item().id(h),
                    }
                };
                let took = crate::with_store(host, |s| match s.machines.iter_mut().find(|m| at(m)) {
                    Some(m) => {
                        let took = m.insert(&item);
                        (took, took)
                    }
                    None => (false, false),
                })
                .unwrap_or(false);
                if took {
                    event.entity.items[0] = if item == machines::LAVA_BUCKET {
                        let h: &dyn Host = host;
                        h.item_key(&mod_api::Identifier::parse("minecraft:bucket").expect("an id")).and_then(|k| mod_api::ItemStack::new(k, 1))
                    } else {
                        stack.shrink(1)
                    };
                    changed = true;
                }
            } else {
                let have = crate::with_store(host, |s| (s.machines.iter().find(|m| at(m)).map_or(0, stored), false)).unwrap_or(0);
                if have > 0
                    && let Some((put, back)) = charge(host, &stack, have.min(CHARGE_RATE))
                {
                    crate::with_store(host, |s| {
                        if let Some(m) = s.machines.iter_mut().find(|m| at(m)) {
                            spend(m, put);
                        }
                        ((), true)
                    });
                    event.entity.items[0] = back;
                    changed = true;
                }
            }
        }
        let shown = crate::with_store(host, |s| (s.machines.iter().find(|m| at(m)).map(Shown::of), false))
            .flatten()
            .unwrap_or(Shown { capacity: kind.capacity(), ..Shown::default() });
        let data = shown.encode();
        if event.entity.data != data {
            event.entity.data = data;
            changed = true;
        }
        if !changed {
            *event.reply = mod_api::BlockEntityTickReply::Unchanged;
        }
    }

    fn screen(&self, _: &dyn Host, event: &mut ScreenEvent<'_>) -> Option<Screen> {
        Kind::of_block(event.block).filter(|k| KINDS.contains(k)).map(|kind| Screen {
            width: 176.0,
            height: 166.0,
            slots: vec![Some(slot_of(kind))],
            inventory_y: 84.0,
            inventory_x: 8.0,
            own_labels: true,
            own_background: true,
            recipe_book: None,
            recipe_book_toggle: None,
        })
    }

    fn screen_draw(&self, _: &dyn ClientHost, event: &mut ScreenDrawEvent<'_>) {
        let Some(kind) = Kind::of_block(event.block).filter(|k| KINDS.contains(k)) else { return };
        let s = Shown::decode(event.data).unwrap_or_default();
        let mut gui = Gui::new(&mut *event.draw, event.origin);
        gui.panel(176.0, 166.0);
        gui.title(kind.name(), 176.0);
        gui.label("Inventory", 8.0, 72.0);
        gui.inventory_slots(8.0, 84.0);
        gui.inner_screen(SCREEN[0], SCREEN[1], SCREEN[2], SCREEN[3]);
        for (i, line) in lines(kind, &s).iter().enumerate() {
            gui.screen_text(line, SCREEN[0] + 4.0, SCREEN[1] + 4.0 + 11.0 * i as f32);
        }
        let [sx, sy] = slot_of(kind);
        gui.slot(if feeds(kind) { Slot::Input } else { Slot::Power }, sx, sy);
        if kind != Kind::Extractor {
            gui.power_bar(POWER_BAR[0], POWER_BAR[1], 52.0, fill(s.stored, s.capacity));
            gui.tab("energy_info", TAB[0], TAB[1]);
        }
        match kind {
            Kind::Extractor => {
                let done = if s.total > 0 { 1.0 - fill(s.left, s.total) } else { 0.0 };
                gui.progress(Progress::Right, 20.0, 56.0, done, Some(0xFF4D_A5A8));
            }
            Kind::Boiler => {
                gui.gauge(STEAM_GAUGE[0], STEAM_GAUGE[1], fill(s.steam, machines::STEAM_MAX), 0xFFD8_D8D8);
                gui.bar(HEAT_BAR[0], HEAT_BAR[1], 4.0, 32.0, fill(s.extra, machines::HEAT_MAX), 0xFFE0_6A1E);
            }
            Kind::Turbine => {
                gui.gauge(STEAM_GAUGE[0], STEAM_GAUGE[1], fill(s.steam, machines::TURBINE_STEAM_MAX), 0xFFD8_D8D8);
            }
            Kind::Solar | Kind::Wind => {
                gui.progress(Progress::Flame, 32.0, 56.0, if s.rate > 0 { 1.0 } else { 0.0 }, Some(0xFF36_E38A));
            }
            Kind::Charger => {}
        }
    }

    fn screen_tooltip(&self, _: &dyn ClientHost, event: &mut ScreenTooltipEvent<'_>) {
        let Some(kind) = Kind::of_block(event.block).filter(|k| KINDS.contains(k)) else { return };
        let s = Shown::decode(event.data).unwrap_or_default();
        let at = event.at;
        if kind != Kind::Extractor && gui_kit::over(at, POWER_BAR) {
            event.lines.extend(gui_kit::power_lines(u64::from(s.stored), u64::from(s.capacity)));
        } else if matches!(kind, Kind::Boiler | Kind::Turbine) && gui_kit::over(at, STEAM_GAUGE) {
            let max = if kind == Kind::Boiler { machines::STEAM_MAX } else { machines::TURBINE_STEAM_MAX };
            event.lines.push(format!("§fSteam: {} / {}", buckets(s.steam), buckets(max)));
        } else if kind == Kind::Boiler && gui_kit::over(at, HEAT_BAR) {
            event.lines.push(format!("§6Heat: {} / {}", s.extra, machines::HEAT_MAX));
            event.lines.push(format!("§7Heating power: {}", gui_kit::fe(u64::from(s.heating))));
        } else if kind != Kind::Extractor && gui_kit::over(at, TAB) {
            event.lines.push(format!("§a{}", kind.name()));
            if s.rate > 0 {
                event.lines.push(format!("§7Producing: {}/t", gui_kit::fe(u64::from(s.rate / 20))));
            }
            event.lines.push(format!("§7Stored: {}", gui_kit::fe(u64::from(s.stored))));
            event.lines.push(format!("§7Capacity: {}", gui_kit::fe(u64::from(s.capacity))));
        } else {
            let [sx, sy] = slot_of(kind);
            if gui_kit::over(at, [sx - 1.0, sy - 1.0, 18.0, 18.0]) {
                event.lines.push(match kind {
                    Kind::Extractor => "§7Put in: Jars of Fairies, Gensokyo Blooms".to_owned(),
                    Kind::Boiler => "§7Put in: extracts, lava, fire charges".to_owned(),
                    _ => "§7Charges a battery or a Kappa Cell".to_owned(),
                });
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_numbers_cross_in_16_bits() {
        let s = Shown { stored: 102_400_000, capacity: 80_000, extra: 7, steam: 16_000, rate: 9_600, left: 3, total: 10, queue: 16, heating: 65_536 };
        let data = s.encode();
        assert_eq!(data.len(), DATA_SLOTS);
        assert!(data.iter().all(|&v| (0..=0xFFFF).contains(&v)));
        assert_eq!(Shown::decode(&data), Some(s));
        assert_eq!(Shown::decode(&data[..3]), None);
    }

    #[test]
    fn every_machine_has_screen_lines_that_fit() {
        let big = Shown { stored: 102_400_000, capacity: 102_400_000, extra: 12, steam: 16_000, rate: 9_600, left: 120, total: 300, queue: 16, heating: 20_000 };
        for kind in KINDS {
            let lines = lines(kind, &big);
            assert!(!lines.is_empty() && lines.len() <= 4, "{kind:?}");
            // About 6 pixels a character in the 94 the screen has for text.
            assert!(lines.iter().all(|l| l.chars().count() <= 16), "{kind:?}: {lines:?}");
        }
    }

    #[test]
    fn a_charge_spends_the_power_the_machine_gives() {
        let mut m = Machine::new(Kind::Charger, "minecraft:overworld", [0, 0, 0]);
        m.power = 3_000;
        spend(&mut m, 2_000);
        assert_eq!(stored(&m), 1_000);
        let mut g = Machine::new(Kind::Solar, "minecraft:overworld", [0, 0, 0]);
        g.made = 500;
        spend(&mut g, 2_000);
        assert_eq!(stored(&g), 0);
    }
}

/// A Doll Charger's power as the game's energy, so other mods' machines and dolls (Alice Dolls'
/// Nitori, standing on it) can draw on it, and their generators fill it.
pub struct ChargerEnergy {
    pub dimension: String,
    pub pos: [i32; 3],
}

impl ChargerEnergy {
    fn with<R>(&self, host: &dyn ServerHost, f: impl FnOnce(&mut Machine) -> (R, bool)) -> Option<R> {
        crate::with_store(host, |s| {
            let i = s.at(Kind::Charger, &self.dimension, self.pos);
            f(&mut s.machines[i])
        })
    }
}

impl mod_api::EnergyHandler for ChargerEnergy {
    fn amount(&self, host: &mut dyn ServerHost) -> u32 {
        self.with(host, |m| (m.power, false)).unwrap_or(0)
    }
    fn capacity(&self, _: &mut dyn ServerHost) -> u32 {
        Kind::Charger.capacity()
    }
    // The store is the mod's own, not the game's: a move counts at once (an aborted transaction
    // does not put it back), as the Kappa pipes' moves into machines do.
    fn insert(&self, host: &mut dyn ServerHost, _: &mod_api::Transaction, amount: u32) -> u32 {
        self.with(host, |m| {
            let went = Kind::Charger.capacity().saturating_sub(m.power).min(amount);
            m.power += went;
            (went, went > 0)
        })
        .unwrap_or(0)
    }
    fn extract(&self, host: &mut dyn ServerHost, _: &mod_api::Transaction, amount: u32) -> u32 {
        self.with(host, |m| {
            let came = m.power.min(amount);
            m.power -= came;
            (came, came > 0)
        })
        .unwrap_or(0)
    }
}
