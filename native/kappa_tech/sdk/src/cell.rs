//! The Kappa Cells: energy blocks that hold as much as Mekanism's energy cubes and take in and
//! give out as much a tick on every side as those cubes output. The Kappa Cell is the Advanced
//! Energy Cube (16,000,000 J, which is 6,400,000 FE, and 6,400 FE a tick); the Upgraded Kappa Cell
//! (a red border) the Elite (25,600,000 FE, 25,600 FE a tick); the Giga Kappa Cell (a gold border)
//! the Ultimate (102,400,000 FE, 102,400 FE a tick).
//!
//! Its energy is the game's own (`Registrar::block_energy`), so Kappa pipes, the Kappa machines
//! beside it and other mods' cables all reach it. Right-click it to see its screen: how full it
//! is and how fast it fills or empties, and a charge slot that fills whatever powered item is put
//! in it from the cell, at the cell's rate. Broken, it drops itself with its energy kept, and set down
//! again it still holds it.

use mod_api::{
    BlockEntityPart, BlockEntityTickEvent, BlockEntityTicksEvent, BlockPart, ClientHost, Compound, Hand, Host,
    ItemStack, LevelRef, ModContainer, ModEnergyBuffer, PlayerRef, Screen, ScreenDrawEvent, ScreenEvent,
    ServerHost, SoundSource, Tag,
};

use crate::machines::{CELL, CREATIVE_CELL, GIGA_CELL, INFINITE_CELL, UPGRADED_CELL, fe};

/// A tier of cell.
#[derive(Debug, PartialEq, Eq)]
pub struct Tier {
    /// Its block (and item).
    pub block: &'static str,
    /// The most it holds.
    pub capacity: u32,
    /// What one insert or one extract moves: its cube's output a tick.
    pub rate: u32,
    /// Creative only: set down new, it is full; and whether it never runs out at all.
    pub full: bool,
    pub infinite: bool,
}

/// The cells, as Mekanism's Advanced, Elite and Ultimate Energy Cubes (16,000,000, 64,000,000 and
/// 256,000,000 J, at 2.5 J to the FE).
/// The two creative cells last: the Creative Kappa Cell, a Giga that comes full, and the Infinite
/// Kappa Cell, which gives what is asked of it for ever, as Mekanism's creative cube.
pub const TIERS: [Tier; 5] = [
    Tier { block: CELL, capacity: 6_400_000, rate: 6_400, full: false, infinite: false },
    Tier { block: UPGRADED_CELL, capacity: 25_600_000, rate: 25_600, full: false, infinite: false },
    Tier { block: GIGA_CELL, capacity: 102_400_000, rate: 102_400, full: false, infinite: false },
    Tier { block: CREATIVE_CELL, capacity: 102_400_000, rate: 102_400, full: true, infinite: false },
    Tier { block: INFINITE_CELL, capacity: i32::MAX as u32, rate: i32::MAX as u32, full: true, infinite: true },
];

/// The Infinite Kappa Cell's energy, as the game's: always full, and what it gives never leaves it.
pub struct InfiniteEnergy;

impl mod_api::EnergyHandler for InfiniteEnergy {
    fn amount(&self, _: &mut dyn ServerHost) -> u32 {
        i32::MAX as u32
    }
    fn capacity(&self, _: &mut dyn ServerHost) -> u32 {
        i32::MAX as u32
    }
    fn insert(&self, _: &mut dyn ServerHost, _: &mod_api::Transaction, _: u32) -> u32 {
        0
    }
    fn extract(&self, _: &mut dyn ServerHost, _: &mod_api::Transaction, amount: u32) -> u32 {
        amount.min(i32::MAX as u32)
    }
}

/// The tier of the cell `block`.
pub fn tier(block: &str) -> Option<&'static Tier> {
    TIERS.iter().find(|t| t.block == block)
}

const ENERGY: &str = "energy";

impl Tier {
    /// The cell's menu type (`data/kappa_tech/horizon/menu/<cell>.json`): its block's id.
    pub fn menu(&self) -> &'static str {
        self.block
    }

    /// The game's buffer for the cell: every side takes in and gives out.
    pub fn buffer(&self) -> ModEnergyBuffer {
        ModEnergyBuffer {
            capacity: self.capacity as i32,
            max_insert: self.rate as i32,
            max_extract: self.rate as i32,
            insert_faces: [true; 6],
            extract_faces: [true; 6],
        }
    }

    /// Its container: the charge slot on its screen, and no side reaching it.
    pub fn container(&self) -> ModContainer {
        ModContainer { slots: 1, faces: Default::default(), inputs: Vec::new(), outputs: Vec::new(), menu: Some(self.menu().to_owned()) }
    }
}

fn key<K: From<&'static str>>(_: &std::collections::BTreeMap<K, Tag>, k: &'static str) -> K {
    k.into()
}

/// The energy a compound holds under `energy`, however the number is kept.
pub fn energy_in(nbt: &Compound) -> u32 {
    let n: i64 = match nbt.get(&key(nbt, ENERGY)) {
        Some(Tag::Int(n)) => i64::from(*n),
        Some(Tag::Long(n)) => *n,
        Some(Tag::Short(n)) => i64::from(*n),
        Some(Tag::Byte(n)) => i64::from(*n),
        _ => 0,
    };
    n.clamp(0, i64::from(i32::MAX)) as u32
}

// ---- The screen's numbers ----

/// The menu's data slots: the energy's low and high 16 bits, and the change since the last tick's
/// low and high 16 bits (16-bit on the wire, as vanilla's).
pub fn data_of(energy: u32, before: Option<u32>) -> Vec<i32> {
    let net = before.map_or(0, |b| i64::from(energy) - i64::from(b)) as i32 as u32;
    vec![(energy & 0xFFFF) as i32, (energy >> 16) as i32, (net & 0xFFFF) as i32, (net >> 16) as i32]
}

/// What [`data_of`] packed: the energy and the change a tick.
pub fn read_data(data: &[i32]) -> Option<(u32, i32)> {
    let [lo, hi, net_lo, rest @ ..] = data else { return None };
    let energy = (*lo as u32 & 0xFFFF) | ((*hi as u32 & 0xFFFF) << 16);
    let net = match rest.first() {
        Some(net_hi) => ((*net_lo as u32 & 0xFFFF) | ((*net_hi as u32 & 0xFFFF) << 16)) as i32,
        None => i32::from((*net_lo & 0xFFFF) as u16 as i16),
    };
    Some((energy, net))
}

/// The screen's lines for a cell of `tier`.
pub fn lines(tier: &Tier, energy: u32, net: i32) -> [String; 4] {
    if tier.infinite {
        return ["Stored: infinite FE".to_owned(), "Holds: infinite FE".to_owned(), "Never runs out".to_owned(), "Creative only".to_owned()];
    }
    let energy = energy.min(tier.capacity);
    let rate = match net {
        0 => "Idle".to_owned(),
        n if n > 0 => format!("Filling: +{} FE/t", fe(n as u32)),
        n => format!("Emptying: -{} FE/t", fe(n.unsigned_abs())),
    };
    [
        format!("Stored: {} FE", fe(energy)),
        format!("Holds: {} FE", fe(tier.capacity)),
        format!("{:.1}% full", f64::from(energy) * 100.0 / f64::from(tier.capacity)),
        rate,
    ]
}

/// What a cell of `tier` holds on a Kappa Server's shelves: a tenth more than anywhere else.
pub fn rack_capacity(tier: &Tier) -> u32 {
    if tier.infinite { tier.capacity } else { tier.capacity.saturating_add(tier.capacity / 10) }
}

/// The tier and energy of a cell stack on a server's shelves, the tenth more counted. Out of the
/// rack [`stack_energy`] counts only what the cell itself holds.
pub fn rack_energy(host: &dyn Host, stack: &ItemStack) -> Option<(&'static Tier, u32)> {
    let (tier, energy) = stack_energy(host, stack)?;
    if tier.infinite || energy < tier.capacity {
        return Some((tier, energy));
    }
    let held = stack.components().and_then(|c| {
        let n = c.as_nbt();
        match n.get(&key(&n, "minecraft:custom_data")).cloned() {
            Some(Tag::Compound(data)) => Some(energy_in(&data)),
            _ => None,
        }
    });
    Some((tier, held.unwrap_or(energy).clamp(tier.capacity, rack_capacity(tier))))
}

/// How tall the screen's bar is filled, of `height` pixels.
pub fn bar(tier: &Tier, energy: u32, height: f32) -> f32 {
    (f64::from(energy.min(tier.capacity)) / f64::from(tier.capacity) * f64::from(height)) as f32
}

// ---- The cell as an item ----

/// The tier of a cell stack and the energy it holds (`minecraft:custom_data`), 0 for a new one.
pub fn stack_energy(host: &dyn Host, stack: &ItemStack) -> Option<(&'static Tier, u32)> {
    let tier = tier(&stack.item().id(host))?;
    let held = stack.components().and_then(|c| {
        let n = c.as_nbt();
        match n.get(&key(&n, "minecraft:custom_data")).cloned() {
            Some(Tag::Compound(data)) if data.contains_key(&key(&data, ENERGY)) => Some(energy_in(&data).min(tier.capacity)),
            _ => None,
        }
    });
    // A creative cell never yet set down is full; the infinite one always is.
    let held = if tier.infinite { None } else { held };
    Some((tier, held.unwrap_or(if tier.full { tier.capacity } else { 0 })))
}

/// A cell item's energy, kept in its custom data (`energy`), as the game's item energy: what other
/// mods' battery slots (Alice Dolls' Nitori), chargers and machines read and fill. It moves at most
/// the cell's rate each call.
pub struct CellItemEnergy {
    item: mod_api::ItemComponentHandler,
    tier: &'static Tier,
}

impl CellItemEnergy {
    pub fn new(place: mod_api::ItemPlace, tier: &'static Tier) -> Option<Self> {
        let component = mod_api::ComponentId::new("minecraft:custom_data")?;
        Some(Self { item: mod_api::ItemComponentHandler::new(place, component), tier })
    }

    fn data(&self, host: &mut dyn ServerHost) -> Compound {
        match self.item.read(host) {
            Some(Tag::Compound(c)) => c,
            _ => Compound::default(),
        }
    }

    /// Rewrites the cell as holding `energy`: `moved` when that went through, else 0.
    fn set(&self, host: &mut dyn ServerHost, tx: &mod_api::Transaction, energy: u32, moved: u32) -> u32 {
        let mut data = self.data(host);
        data.insert(ENERGY.into(), Tag::Int(energy.min(i32::MAX as u32) as i32));
        if self.item.write(host, tx, Some(Tag::Compound(data))) { moved } else { 0 }
    }
}

impl mod_api::EnergyHandler for CellItemEnergy {
    fn amount(&self, host: &mut dyn ServerHost) -> u32 {
        energy_in(&self.data(host)).min(self.tier.capacity)
    }
    fn capacity(&self, _: &mut dyn ServerHost) -> u32 {
        self.tier.capacity
    }
    fn insert(&self, host: &mut dyn ServerHost, tx: &mod_api::Transaction, amount: u32) -> u32 {
        let held = self.amount(host);
        match amount.min(self.tier.rate).min(self.tier.capacity.saturating_sub(held)) {
            0 => 0,
            went => self.set(host, tx, held + went, went),
        }
    }
    fn extract(&self, host: &mut dyn ServerHost, tx: &mod_api::Transaction, amount: u32) -> u32 {
        let held = self.amount(host);
        match amount.min(self.tier.rate).min(held) {
            0 => 0,
            came => self.set(host, tx, held - came, came),
        }
    }
}

/// A cell of `tier` holding `energy`.
pub fn cell_stack(host: &dyn Host, tier: &Tier, energy: u32) -> Option<ItemStack> {
    let item = host.item_key(&mod_api::Identifier::parse(tier.block).ok()?)?;
    let mut stack = ItemStack::new(item, 1)?;
    if energy > 0 {
        let mut data = Compound::new();
        data.insert(ENERGY.into(), Tag::Int(energy.min(tier.capacity) as i32));
        let mut patch = Compound::new();
        patch.insert("minecraft:custom_data".into(), Tag::Compound(data));
        stack.apply_components(&patch).ok()?;
    }
    Some(stack)
}

/// The text under `name` in `nbt`.
pub fn text_in(nbt: &Compound, name: &'static str) -> Option<String> {
    match nbt.get(&key(nbt, name)) {
        Some(Tag::String(s)) => Some(s.to_string_lossy()),
        _ => None,
    }
}

/// A cell stack with its energy set to `energy`, all else of it kept.
pub fn with_energy(mut stack: ItemStack, energy: u32) -> Option<ItemStack> {
    let mut data = stack
        .components()
        .and_then(|c| {
            let n = c.as_nbt();
            match n.get(&key(&n, "minecraft:custom_data")).cloned() {
                Some(Tag::Compound(data)) => Some(data),
                _ => None,
            }
        })
        .unwrap_or_default();
    data.insert(ENERGY.into(), Tag::Int(energy.min(i32::MAX as u32) as i32));
    let mut patch = Compound::new();
    patch.insert("minecraft:custom_data".into(), Tag::Compound(data));
    stack.apply_components(&patch).ok()?;
    Some(stack)
}

/// A cell stack's tooltip.
pub fn item_lines(tier: &Tier, energy: u32) -> Vec<String> {
    if tier.infinite {
        return vec![
            "§7Stored: infinite FE".to_owned(),
            "§7Gives out all that is asked of it, every side, and never runs out".to_owned(),
            "§8Creative only".to_owned(),
        ];
    }
    vec![
        format!("§7Stored: {} / {} FE", fe(energy), fe(tier.capacity)),
        format!("§7Takes in and gives out {} FE a tick, every side", fe(tier.rate)),
        "§8Right-click it placed for its screen and charge slot".to_owned(),
    ]
}

fn creative(host: &dyn Host, player: PlayerRef) -> bool {
    player.has_infinite_materials(host) == Some(true)
}

fn is_air(block: &str) -> bool {
    matches!(block, "minecraft:air" | "minecraft:cave_air" | "minecraft:void_air")
}

/// The tier and energy of the cell standing at `pos`.
pub fn energy_at(host: &dyn ServerHost, level: LevelRef, pos: [i32; 3]) -> Option<(&'static Tier, u32)> {
    let tier = tier(&level.block(host, pos)?.id(host))?;
    let energy = host.block_entity(level, pos).and_then(|e| e.data(host)).map_or(0, |d| energy_in(&d));
    Some((tier, energy.min(tier.capacity)))
}

/// A right-click on a block: the cell's screen opens for a click on a cell (unless the player
/// sneaks with something in hand, to place it), and a charged cell in hand is set down holding its
/// energy. `None` when it is neither, so the click goes on as usual.
pub fn click_block(host: &mut dyn ServerHost, click: &mod_api::BlockClick<'_>) -> Option<()> {
    let player = host.player(click.player)?;
    let level = player.level(host)?;
    let here = level.block(host, click.pos)?.id(host);
    let sneaking = player.is_secondary_use_active(host) == Some(true);
    if tier(&here).is_some() && !(sneaking && click.stack.is_some()) {
        if !crate::fresh_click(click.player) {
            return Some(());
        }
        let entity = host.block_entity(level, click.pos)?;
        if let Some(t) = tier(&here) {
            crate::ensure_slots(host, entity, t.container().slots);
        }
        let _ = player.open_menu(host, entity);
        return Some(());
    }
    // A charged cell set down: an empty one places as any block.
    let stack = click.stack?;
    let (held, energy) = stack_energy(host, stack)?;
    if energy == 0 || crate::machines::Kind::of_block(&here).is_some() {
        return None;
    }
    let face = click.hit.face;
    let target = [click.pos[0] + face[0], click.pos[1] + face[1], click.pos[2] + face[2]];
    if !is_air(&level.block(host, target)?.id(host)) {
        return None;
    }
    if !crate::fresh_click(click.player) {
        return Some(());
    }
    let state = host.block_state_id(held.block)?;
    player.place_block(host, level, target, state, true).ok()?;
    let entity = host.block_entity(level, target)?;
    let mut data = entity.data(host).unwrap_or_default();
    data.insert(ENERGY.into(), Tag::Int(energy as i32));
    if entity.replace_data(host, data).is_err() {
        let air = host.block_state_id("minecraft:air")?;
        let _ = level.set_block(host, target, air, mod_api::BlockUpdateFlags::default());
        return Some(());
    }
    if !creative(host, player) {
        let slot = if click.hand == Hand::Off { 40 } else { player.selected_slot(host)? as u32 };
        let _ = player.set_inventory_slot(host, slot, stack.clone().shrink(1));
    }
    level.play_sound(host, "minecraft:block.metal.place", target.map(|v| f64::from(v) + 0.5), SoundSource::Blocks, 1.0, 1.0);
    Some(())
}

/// A cell broken: it drops itself with its energy (its loot table drops nothing), except for a
/// creative player.
pub fn broken(host: &mut dyn ServerHost, pos: [i32; 3]) {
    let Some(player) = host.players().acting_player() else { return };
    if creative(host, player) {
        return;
    }
    let Some(level) = player.level(host) else { return };
    let Some((tier, energy)) = energy_at(host, level, pos) else { return };
    let Some(cell) = cell_stack(host, tier, energy) else { return };
    let [x, y, z] = pos.map(|v| f64::from(v) + 0.5);
    let _ = level.spawn_item(host, x, y, z, cell, 10);
}

// ---- The block entity: its numbers each tick, and its screen ----

pub struct CellPart;

#[mod_api::horizon_part]
impl BlockPart for CellPart {}

#[mod_api::horizon_part]
impl BlockEntityPart for CellPart {
    fn block_entity_ticks(&self, _: &dyn Host, event: &mut BlockEntityTicksEvent<'_>) {
        if tier(event.block).is_some() {
            event.ticks = true;
        }
    }

    fn block_entity_tick(&self, host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent<'_>) {
        let infinite = event.entity.id().ends_with("infinite_kappa_cell");
        let mut energy = if infinite { i32::MAX as u32 } else { energy_in(&event.entity.nbt) };
        // The charge slot: what is in it is filled from the cell, at most the cell's rate a tick.
        let mut charged = false;
        if event.entity.items.is_empty() {
            event.entity.items.resize(1, None);
        }
        if let (Some(tier), Some(stack)) = (tier(event.entity.id()), event.entity.items[0].clone())
            && energy > 0
            && let Some((put, back)) = crate::screens::charge(host, &stack, energy.min(tier.rate))
        {
            event.entity.items[0] = back;
            if !infinite {
                energy -= put.min(energy);
                event.entity.nbt.insert(ENERGY.into(), Tag::Int(energy as i32));
            }
            charged = true;
        }
        let before = read_data(&event.entity.data).map(|(e, _)| e);
        let data = data_of(energy, before);
        if event.entity.data == data && !charged {
            *event.reply = mod_api::BlockEntityTickReply::Unchanged;
        } else {
            event.entity.data = data;
        }
    }

    fn screen(&self, _: &dyn Host, event: &mut ScreenEvent<'_>) -> Option<Screen> {
        tier(event.block).map(|_| Screen {
            width: 176.0,
            height: 166.0,
            slots: vec![Some(CHARGE_SLOT)],
            inventory_y: 84.0,
            inventory_x: 8.0,
            own_labels: true,
            own_background: true,
            recipe_book: None,
            recipe_book_toggle: None,
        })
    }

    fn screen_draw(&self, host: &dyn ClientHost, event: &mut ScreenDrawEvent<'_>) {
        let Some(tier) = tier(event.block) else { return };
        let (energy, net) = read_data(event.data).unwrap_or((0, 0));
        let mut gui = crate::gui_kit::Gui::new(&mut *event.draw, event.origin);
        // Mekanism's energy cube screen: the panel, the inner screen with its numbers, the bar.
        gui.panel(176.0, 166.0);
        gui.title(&tier_name(tier), 176.0);
        gui.label("Inventory", 8.0, 72.0);
        gui.inventory_slots(8.0, 84.0);
        gui.inner_screen(CELL_SCREEN[0], CELL_SCREEN[1], CELL_SCREEN[2], CELL_SCREEN[3]);
        gui.slot(crate::gui_kit::Slot::Power, CHARGE_SLOT[0], CHARGE_SLOT[1]);
        for (i, line) in lines(tier, energy, net).iter().enumerate() {
            gui.screen_text(line, CELL_SCREEN[0] + 4.0, CELL_SCREEN[1] + 4.0 + 11.0 * i as f32);
        }
        let fill = energy.min(tier.capacity) as f32 / tier.capacity.max(1) as f32;
        gui.power_bar(CELL_BAR[0], CELL_BAR[1], 52.0, fill);
        gui.tab("energy_info", -26.0, 6.0);
        if let Some(item) = mod_api::Identifier::parse(tier.block).ok().and_then(|id| host.item_key(&id)) {
            gui.item(item, 152.0, 4.0);
        }
    }

    fn screen_tooltip(&self, _: &dyn ClientHost, event: &mut mod_api::ScreenTooltipEvent<'_>) {
        let Some(tier) = tier(event.block) else { return };
        let (energy, net) = read_data(event.data).unwrap_or((0, 0));
        if crate::gui_kit::over(event.at, CELL_BAR) {
            event.lines.extend(crate::gui_kit::power_lines(u64::from(energy), u64::from(tier.capacity)));
        } else if crate::gui_kit::over(event.at, [CHARGE_SLOT[0] - 1.0, CHARGE_SLOT[1] - 1.0, 18.0, 18.0]) && event.lines.is_empty() {
            event.lines.push("§aCharge slot".to_owned());
            event.lines.push("§7Fills a powered item from this cell".to_owned());
        } else if crate::gui_kit::over(event.at, [-26.0, 6.0, 26.0, 26.0]) {
            event.lines.push(format!("§a{}", tier_name(tier)));
            event.lines.push(format!("§7Rate: {} FE/t", fe(tier.rate)));
            event.lines.push(format!("§7Net: {}{} FE/t", if net > 0 { "+" } else { "" }, net));
        }
    }
}

const CELL_SCREEN: [f32; 4] = [8.0, 17.0, 132.0, 50.0];
/// The charge slot, between the numbers and the bar.
const CHARGE_SLOT: [f32; 2] = [144.0, 35.0];
const CELL_BAR: [f32; 4] = [164.0, 15.0, 6.0, 54.0];

/// `kappa_tech:upgraded_kappa_cell` as `Upgraded Kappa Cell`.
pub fn tier_name(tier: &Tier) -> String {
    let path = tier.block.rsplit(':').next().unwrap_or(tier.block);
    path.split('_')
        .map(|w| {
            let mut c = w.chars();
            c.next().map_or_else(String::new, |f| f.to_uppercase().collect::<String>() + c.as_str())
        })
        .collect::<Vec<_>>()
        .join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_rack_gives_every_cell_but_the_infinite_one_a_tenth_more() {
        assert_eq!(rack_capacity(&TIERS[0]), 7_040_000);
        for t in &TIERS {
            assert!(rack_capacity(t) <= i32::MAX as u32);
            assert_eq!(rack_capacity(t) == t.capacity, t.infinite);
        }
    }

    #[test]
    fn the_creative_cells_come_full_and_the_infinite_one_never_empties() {
        let creative = tier(CREATIVE_CELL).unwrap();
        let infinite = tier(INFINITE_CELL).unwrap();
        assert!(creative.full && !creative.infinite && infinite.infinite);
        assert_eq!(creative.capacity, TIERS[2].capacity);
        assert!(TIERS[..3].iter().all(|t| !t.full && !t.infinite));
        assert_eq!(lines(infinite, 0, 0)[0], "Stored: infinite FE");
        assert_eq!(tier_name(infinite), "Infinite Kappa Cell");
    }

    #[test]
    fn they_hold_what_mekanisms_energy_cubes_hold() {
        // The Advanced, Elite and Ultimate cubes' joules and joules a tick out, at Mekanism's
        // 0.4 FE to the joule.
        for (t, (j, out)) in TIERS.iter().zip([(16_000_000u64, 16_000u64), (64_000_000, 64_000), (256_000_000, 256_000)]) {
            assert_eq!(u64::from(t.capacity), j * 2 / 5, "{}", t.block);
            assert_eq!(u64::from(t.rate), out * 2 / 5, "{}", t.block);
            let b = t.buffer();
            assert_eq!((b.capacity as u32, b.max_insert as u32, b.max_extract as u32), (t.capacity, t.rate, t.rate));
            assert!(b.insert_faces.iter().chain(&b.extract_faces).all(|&f| f));
            assert_eq!(tier(t.block), Some(t));
        }
        assert_eq!(tier("minecraft:stone"), None);
    }

    #[test]
    fn the_screen_numbers_cross_in_16_bits() {
        for (energy, before, net) in [
            (0, None, 0),
            (6_400_000, Some(6_393_600), 6_400),
            (65_536, Some(77_336), -11_800),
            (102_400_000, Some(0), 102_400_000),
            (0, Some(102_400), -102_400),
        ] {
            let data = data_of(energy, before);
            assert!(data.iter().all(|&d| (0..=0xFFFF).contains(&d)), "{data:?}");
            assert_eq!(read_data(&data), Some((energy, net)));
        }
        assert_eq!(read_data(&[]), None);
        // A wire that gives the 16 bits back signed reads the same.
        let mut signed = data_of(65_535, Some(77_335));
        signed.iter_mut().for_each(|d| *d = i32::from(*d as u16 as i16));
        assert_eq!(read_data(&signed), Some((65_535, -11_800)));
    }

    #[test]
    fn the_screen_reads_well() {
        let [stored, holds, full, rate] = lines(&TIERS[0], 3_200_000, -6_400);
        assert_eq!(stored, "Stored: 3,200,000 FE");
        assert_eq!(holds, "Holds: 6,400,000 FE");
        assert_eq!(full, "50.0% full");
        assert_eq!(rate, "Emptying: -6,400 FE/t");
        assert_eq!(lines(&TIERS[0], 0, 0)[3], "Idle");
        assert_eq!(lines(&TIERS[2], 0, 0)[1], "Holds: 102,400,000 FE");
        assert_eq!(bar(&TIERS[0], 3_200_000, 56.0), 28.0);
        assert_eq!(bar(&TIERS[0], 99_000_000, 56.0), 56.0);
        assert_eq!(bar(&TIERS[2], 51_200_000, 56.0), 28.0);
    }

    #[test]
    fn energy_reads_however_it_is_kept() {
        let mut c = Compound::new();
        assert_eq!(energy_in(&c), 0);
        c.insert(ENERGY.into(), Tag::Long(70_000_000));
        assert_eq!(energy_in(&c), 70_000_000);
        c.insert(ENERGY.into(), Tag::Int(1234));
        assert_eq!(energy_in(&c), 1234);
        c.insert(ENERGY.into(), Tag::Int(-5));
        assert_eq!(energy_in(&c), 0);
    }
}
