//! The Kappa Cell: an energy block that holds as much as Mekanism's Advanced Energy Cube
//! (16,000,000 J, which is 6,400,000 FE) and takes in and gives out 6,400 FE a tick on every side,
//! as that cube outputs.
//!
//! Its energy is the game's own (`Registrar::block_energy`), so Kappa pipes, the Kappa machines
//! beside it and other mods' cables all reach it. Right-click it to see its screen: how full it
//! is and how fast it fills or empties. Broken, it drops itself with its energy kept, and set down
//! again it still holds it.

use mod_api::{
    BlockEntityPart, BlockEntityTickEvent, BlockEntityTicksEvent, BlockPart, ClientHost, Compound, Hand, Host,
    ItemStack, LevelRef, ModContainer, ModEnergyBuffer, PlayerRef, Screen, ScreenDrawEvent, ScreenEvent,
    ServerHost, SoundSource, Tag,
};

use crate::machines::{CELL, fe};

/// Mekanism's Advanced Energy Cube: 16,000,000 J at 2.5 J to the FE.
pub const CAPACITY: u32 = 6_400_000;
/// What one insert or one extract moves: the advanced cube's output a tick.
pub const RATE: u32 = 6_400;
/// The cell's menu type (`data/kappa_tech/horizon/menu/kappa_cell.json`).
pub const MENU: &str = "kappa_tech:kappa_cell";
const ENERGY: &str = "energy";

/// The game's buffer for the cell: every side takes in and gives out.
pub fn buffer() -> ModEnergyBuffer {
    ModEnergyBuffer {
        capacity: CAPACITY as i32,
        max_insert: RATE as i32,
        max_extract: RATE as i32,
        insert_faces: [true; 6],
        extract_faces: [true; 6],
    }
}

/// Its container: the one slot its menu needs, hidden, and no side reaching it.
pub fn container() -> ModContainer {
    ModContainer { slots: 1, faces: Default::default(), inputs: Vec::new(), outputs: Vec::new(), menu: Some(MENU.to_owned()) }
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
    n.clamp(0, i64::from(CAPACITY)) as u32
}

// ---- The screen's numbers ----

/// The menu's data slots: the energy's low and high 16 bits, and the change since the last tick
/// (16-bit on the wire, as vanilla's).
pub fn data_of(energy: u32, before: Option<u32>) -> Vec<i32> {
    let net = before.map_or(0, |b| i64::from(energy) - i64::from(b)).clamp(-32_768, 32_767) as i32;
    vec![(energy & 0xFFFF) as i32, (energy >> 16) as i32, net & 0xFFFF]
}

/// What [`data_of`] packed: the energy and the change a tick.
pub fn read_data(data: &[i32]) -> Option<(u32, i32)> {
    let [lo, hi, net, ..] = data else { return None };
    let energy = (*lo as u32 & 0xFFFF) | ((*hi as u32 & 0xFFFF) << 16);
    Some((energy.min(CAPACITY), i32::from((*net & 0xFFFF) as u16 as i16)))
}

/// The screen's lines.
pub fn lines(energy: u32, net: i32) -> [String; 4] {
    let rate = match net {
        0 => "Idle".to_owned(),
        n if n > 0 => format!("Filling: +{} FE/t", fe(n as u32)),
        n => format!("Emptying: -{} FE/t", fe(n.unsigned_abs())),
    };
    [
        format!("Stored: {} FE", fe(energy)),
        format!("Holds: {} FE", fe(CAPACITY)),
        format!("{:.1}% full", f64::from(energy) * 100.0 / f64::from(CAPACITY)),
        rate,
    ]
}

/// How tall the screen's bar is filled, of `height` pixels.
pub fn bar(energy: u32, height: f32) -> f32 {
    (f64::from(energy.min(CAPACITY)) / f64::from(CAPACITY) * f64::from(height)) as f32
}

// ---- The cell as an item ----

/// The energy a Kappa Cell stack holds (`minecraft:custom_data`), 0 for a new one.
pub fn stack_energy(host: &dyn Host, stack: &ItemStack) -> Option<u32> {
    if stack.item().id(host) != CELL {
        return None;
    }
    let held = stack.components().and_then(|c| {
        let n = c.as_nbt();
        match n.get(&key(&n, "minecraft:custom_data")).cloned() {
            Some(Tag::Compound(data)) => Some(energy_in(&data)),
            _ => None,
        }
    });
    Some(held.unwrap_or(0))
}

/// A Kappa Cell holding `energy`.
pub fn cell_stack(host: &dyn Host, energy: u32) -> Option<ItemStack> {
    let item = host.item_key(&mod_api::Identifier::parse(CELL).ok()?)?;
    let mut stack = ItemStack::new(item, 1)?;
    if energy > 0 {
        let mut data = Compound::new();
        data.insert(ENERGY.into(), Tag::Int(energy.min(CAPACITY) as i32));
        let mut patch = Compound::new();
        patch.insert("minecraft:custom_data".into(), Tag::Compound(data));
        stack.apply_components(&patch).ok()?;
    }
    Some(stack)
}

/// A cell stack's tooltip.
pub fn item_lines(energy: u32) -> Vec<String> {
    vec![
        format!("§7Stored: {} / {} FE", fe(energy), fe(CAPACITY)),
        format!("§7Takes in and gives out {} FE a tick, every side", fe(RATE)),
        "§8Right-click it placed to see its screen".to_owned(),
    ]
}

fn creative(host: &dyn Host, player: PlayerRef) -> bool {
    player.has_infinite_materials(host) == Some(true)
}

fn is_air(block: &str) -> bool {
    matches!(block, "minecraft:air" | "minecraft:cave_air" | "minecraft:void_air")
}

/// The energy of the cell standing at `pos`.
pub fn energy_at(host: &dyn ServerHost, level: LevelRef, pos: [i32; 3]) -> Option<u32> {
    if level.block(host, pos)?.id(host) != CELL {
        return None;
    }
    Some(energy_in(&host.block_entity(level, pos)?.data(host)?))
}

/// A right-click on a block: the cell's screen opens for a click on a cell (unless the player
/// sneaks with something in hand, to place it), and a charged cell in hand is set down holding its
/// energy. `None` when it is neither, so the click goes on as usual.
pub fn click_block(host: &mut dyn ServerHost, click: &mod_api::BlockClick<'_>) -> Option<()> {
    let player = host.player(click.player)?;
    let level = player.level(host)?;
    let here = level.block(host, click.pos)?.id(host);
    let sneaking = player.is_secondary_use_active(host) == Some(true);
    if here == CELL && !(sneaking && click.stack.is_some()) {
        if !crate::fresh_click(click.player) {
            return Some(());
        }
        let entity = host.block_entity(level, click.pos)?;
        let _ = player.open_menu(host, entity);
        return Some(());
    }
    // A charged cell set down: an empty one places as any block.
    let stack = click.stack?;
    let energy = stack_energy(host, stack)?;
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
    let state = host.block_state_id(CELL)?;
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
    let energy = energy_at(host, level, pos).unwrap_or(0);
    let Some(cell) = cell_stack(host, energy) else { return };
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
        if event.block == CELL {
            event.ticks = true;
        }
    }

    fn block_entity_tick(&self, _: &mut dyn ServerHost, event: &mut BlockEntityTickEvent<'_>) {
        let energy = energy_in(&event.entity.nbt);
        let before = read_data(&event.entity.data).map(|(e, _)| e);
        let data = data_of(energy, before);
        if event.entity.data == data {
            *event.reply = mod_api::BlockEntityTickReply::Unchanged;
        } else {
            event.entity.data = data;
        }
    }

    fn screen(&self, _: &dyn Host, event: &mut ScreenEvent<'_>) -> Option<Screen> {
        (event.block == CELL).then(|| Screen {
            width: 176.0,
            height: 166.0,
            slots: vec![None],
            inventory_y: 84.0,
            inventory_x: 8.0,
            own_labels: false,
            own_background: false,
            recipe_book: None,
            recipe_book_toggle: None,
        })
    }

    fn screen_draw(&self, host: &dyn ClientHost, event: &mut ScreenDrawEvent<'_>) {
        if event.block != CELL {
            return;
        }
        let [x, y] = event.origin;
        let (energy, net) = read_data(event.data).unwrap_or((0, 0));
        let draw = &mut *event.draw;
        // The bar, as Mekanism's cube shows it: a frame, dark inside, filled from the bottom.
        let (bx, by, bw, bh) = (x + 10.0, y + 17.0, 16.0, 56.0);
        draw.fill([bx - 1.0, by - 1.0, bw + 2.0, bh + 2.0], 0xFF37_3737);
        draw.fill([bx, by, bw, bh], 0xFF10_1810);
        let h = bar(energy, bh);
        if h > 0.0 {
            draw.fill([bx, by + bh - h, bw, h], 0xFF2E_8F5E);
            draw.fill([bx + 2.0, by + bh - h, 3.0, h], 0xFF62_B898);
        }
        for (i, line) in lines(energy, net).iter().enumerate() {
            draw.text(line, [x + 34.0, y + 20.0 + 13.0 * i as f32], 0xFF40_4040, false);
        }
        if let Some(item) = mod_api::Identifier::parse(CELL).ok().and_then(|id| host.item_key(&id)) {
            draw.item(item, [x + 152.0, y + 6.0], 16.0);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_holds_what_the_advanced_energy_cube_holds() {
        // 16,000,000 J and 16,000 J/t out, at Mekanism's 0.4 FE to the joule.
        assert_eq!(CAPACITY, 16_000_000 * 2 / 5);
        assert_eq!(RATE, 16_000 * 2 / 5);
        let b = buffer();
        assert_eq!((b.capacity, b.max_insert, b.max_extract), (6_400_000, 6_400, 6_400));
        assert!(b.insert_faces.iter().chain(&b.extract_faces).all(|&f| f));
    }

    #[test]
    fn the_screen_numbers_cross_in_16_bits() {
        for (energy, before, net) in [(0, None, 0), (6_400_000, Some(6_393_600), 6_400), (65_536, Some(77_336), -11_800)] {
            let data = data_of(energy, before);
            assert!(data.iter().all(|&d| (0..=0xFFFF).contains(&d)), "{data:?}");
            assert_eq!(read_data(&data), Some((energy, net)));
        }
        assert_eq!(read_data(&[]), None);
        // A wire that gives the 16 bits back signed reads the same.
        assert_eq!(read_data(&[-1, 0, -11_800i32]), Some((65_535, -11_800)));
    }

    #[test]
    fn the_screen_reads_well() {
        let [stored, holds, full, rate] = lines(3_200_000, -6_400);
        assert_eq!(stored, "Stored: 3,200,000 FE");
        assert_eq!(holds, "Holds: 6,400,000 FE");
        assert_eq!(full, "50.0% full");
        assert_eq!(rate, "Emptying: -6,400 FE/t");
        assert_eq!(lines(0, 0)[3], "Idle");
        assert_eq!(bar(3_200_000, 56.0), 28.0);
        assert_eq!(bar(99_000_000, 56.0), 56.0);
    }

    #[test]
    fn energy_reads_however_it_is_kept() {
        let mut c = Compound::new();
        assert_eq!(energy_in(&c), 0);
        c.insert(ENERGY.into(), Tag::Long(7_000_000));
        assert_eq!(energy_in(&c), CAPACITY);
        c.insert(ENERGY.into(), Tag::Int(1234));
        assert_eq!(energy_in(&c), 1234);
    }
}
