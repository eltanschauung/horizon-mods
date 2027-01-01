//! Kappa Tech for Horizon: Kappa machines that make power (FE) out of fairies and flowers, for
//! the Touhou mods. MIT licensed.
//!
//! Catch Touhou Mobs' fairies in a Fairy Jar (right-click one with the jar): a jar holds up to
//! eight fairies of one kind, and no other mob. Set a jar down and its fairies float in it. The
//! Kappa Extractor milks a jar (Fairy Milk by the fairies' rarity and number, and the jar back
//! with them in it) and presses the rare Gensokyo Bloom, which Alice's Yuuka and Wakasagi dolls
//! sometimes find at their work, into Bloom Nectar. The Kappa Boiler heats both into power, with
//! heat from lava buckets and fire charges or, with neither, from its own power. Its power goes
//! into the Kappa Cells and Doll Chargers beside it (and other mods' energy blocks), and a Doll
//! Charger looks after the Alice dolls near it: Alice Dolls heals them and their love grows.
//!
//! The Kappa Cell holds 6,400,000 FE, as Mekanism's Advanced Energy Cube, the Upgraded and Giga
//! Kappa Cells as the Elite and Ultimate ones, and each shows it on its screen (`cell.rs`). Solar
//! and Wind Generators make power as Mekanism's do (`machines.rs`, `wind.rs`). Kappa energy and item pipes, after Pipez, carry power and items between
//! blocks: the Kappa Wrench sets each end to give, pull or neither (`pipes.rs`).
//!
//! Right-click a machine with what it takes to put it in, and with an empty hand to see how it is.
//! The machines of a world are kept in `<world>/kappa_tech/machines.tsv`; the chargers looking
//! after dolls now in `<world>/kappa_tech/chargers.tsv`, which Alice Dolls reads.

mod cell;
mod chests;
mod terminal;
mod drops;
mod terminal_tools;
mod converter;
mod infuser;
pub mod vexp;
pub mod vexp_rest;
pub mod wrench;
pub mod fairies;
mod jars;
pub mod machines;
mod pipes;
mod recipes;
mod wind;
mod gui_kit;
mod screens;
mod energies;
mod altar_schematic;
mod portal_schematic;
mod shrine;
mod altar_screen;
mod face_screen;
mod faces;
mod gadget;
mod shrine_net;
mod shrine_screen;
mod guide;
mod jei;
mod guide_book;
mod guide_recipes;
mod server;
mod drive;
pub mod hearts;
mod pe_apple;

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{LazyLock, Mutex};
use std::time::{Duration, Instant};

use mod_api::{
    BreakBlockEvent, ClientHost, EntityInteractEvent, Flow, Hand, Host, HostSide, HostTransaction,
    InteractionResult, ItemPart, ItemPlace, ItemResource, ItemStack, LevelRef, Registrar, RegistrationContext,
    RightClickBlockEvent, ServerHost, ServerTickEvent, ServerTickPhase, SoundSource, Text, TooltipEvent,
};

use machines::*;

#[derive(Default)]
struct Mod;

/// Alice's dolls: their own mob since Alice Dolls 0.43 (chickens before), tagged with their owner.
const DOLL_KINDS: [&str; 2] = ["alice_dolls:doll", "minecraft:chicken"];
const DOLL_OWNER_TAG: &str = "alice_dolls.owner.";

/// Nitori's PE Generators: (item, kind, most PE, seconds idle before it fills, seconds a fill of 10).
/// Alice Dolls fills and spends them; these numbers are hers. The Max PE Generator is creative's.
pub const PE_GENERATORS: [(&str, &str, u32, u32, u32); 4] = [
    ("kappa_tech:pe_generator_recharge", "Recharge", 60, 3, 2),
    ("kappa_tech:pe_generator_balanced", "Balanced", 100, 5, 4),
    ("kappa_tech:pe_generator_capacity", "Capacity", 160, 10, 6),
    (MAX_PE_GENERATOR, "Max", 250, 0, 0),
];
pub const MAX_PE_GENERATOR: &str = "kappa_tech:pe_generator_creative";

/// A PE Generator's kind under its name, what it holds, and what it does.
fn pe_lines(id: &str, stack: &ItemStack) -> Option<Vec<String>> {
    let (_, kind, max, wait, every) = PE_GENERATORS.iter().find(|g| g.0 == id)?;
    let data = stack.components().and_then(|c| match c.as_nbt().get(&"minecraft:custom_data".into()).cloned() {
        Some(mod_api::Tag::Compound(d)) => Some(d),
        _ => None,
    });
    let int = |k: &'static str| match data.as_ref().and_then(|d| d.get(&k.into()).cloned()) {
        Some(mod_api::Tag::Int(v)) => v.max(0) as u32,
        Some(mod_api::Tag::Byte(v)) => v.max(0) as u32,
        _ => 0,
    };
    let (pe, primed) = (int("kappa_pe"), int("kappa_pe_primed") != 0);
    if id == MAX_PE_GENERATOR {
        return Some(vec![format!("§d{kind}"), format!("§7{max} / {max} PE"), "§7Creative only: always full, it never runs down".to_owned()]);
    }
    let mut lines = vec![format!("§b{kind}"), format!("§7{pe} / {max} PE")];
    if primed {
        lines.push(format!("§7Fills itself: 10 PE every {every}s, {wait}s after she last flew"));
    } else {
        lines.push("§7Put it in a Nitori Doll's slots: she fills it from point items in her inventory, 10 PE each".to_owned());
    }
    lines.push("§7While it holds PE, Nitori flies for free: a PE every 2 seconds aloft".to_owned());
    Some(lines)
}

pub fn tooltip_for(item: &str) -> Option<&'static str> {
    Some(match item {
        server::SERVER => "A rack for 20 Kappa Cells or Kappa Drives, never both, three blocks tall. Racks side by side join as one, and every fifth holds 10 more",
        "kappa_tech:pe_generator_recharge" | "kappa_tech:pe_generator_balanced" | "kappa_tech:pe_generator_capacity" | MAX_PE_GENERATOR => {
            "Goes in a Nitori Doll's slots: while it holds Point Energy she flies for free"
        }
        guide::GUIDE => "Nitori's notes on all of Kappa Tech, with pictures and recipes. Right-click to read",
        FAIRY_JAR => "Right-click a fairy of Touhou Mobs to catch it: up to 8 of one kind",
        JAR_OF_FAIRY => "Fairies, ready for the Kappa Extractor",
        BLOOM => "A rare flower Yuuka and Wakasagi dolls find at their work",
        FAIRY_MILK => "Boil it in a Kappa Boiler: 150 FE and 700 mB of steam",
        NECTAR => "Boil it in a Kappa Boiler: 6,000 FE, no steam. Pays even heated with power",
        EXTRACTOR => "Milks fairies in jars and presses Gensokyo Blooms. Needs no power",
        BOILER => "Boils Fairy Milk and Bloom Nectar into steam and a little power. Heat: burning furnaces on gas pipes, lava, fire charges, or FE. A Fairy Jar on top milks into it",
        CELL => "Holds 6,400,000 FE, as an Advanced Energy Cube",
        UPGRADED_CELL => "Holds 25,600,000 FE, as an Elite Energy Cube",
        GIGA_CELL => "Holds 102,400,000 FE, as an Ultimate Energy Cube",
        machines::CREATIVE_CELL => "Old creative cell: a Giga Kappa Cell that comes full (the creative tab now has a full Giga Kappa Cell)",
        machines::INFINITE_CELL => "Creative only: never runs out, as Mekanism's Creative Energy Cube",
        SOLAR => "Makes 5 FE a tick in sunlight with open sky above it, a fifth of that in rain",
        WIND => "Makes 4 FE a tick at Y 24, rising to 16 FE a tick at Y 255. Needs 4 blocks of open air above it",
        GIGA_ALLOY => "Upgraded Kappa Alloy infused with 80 diamond infuse. Crafts the Giga Kappa Cell",
        infuser::INFUSER => "Infuses items, as Mekanism's: Kappa Alloy and diamonds make Upgraded Kappa Alloy. 20 FE a tick",
        converter::CONVERTER => "Makes Virtual Experience: 1 level from 500,000 FE, or from a max point and a power item. Brooms, spells and gaps spend it",
        infuser::KAPPA_ALLOY => "Crafted from iron and gold. Infuse it with diamond for Upgraded Kappa Alloy",
        infuser::UPGRADED_ALLOY => "Kappa Alloy infused with diamond. Crafts the Nitori Doll, the Upgraded Kappa Cell and the generators",
        CHARGER => "Spends power to look after the Alice dolls within 8 blocks: they heal and their love grows",
        ENERGY_PIPE => "Carries up to 6,400 FE a tick between energy blocks. The Kappa Wrench sets each end: giving, pulling or disconnected",
        ITEM_PIPE => "Carries items, 8 each half second. The Kappa Wrench sets each end: giving, pulling or disconnected",
        GAS_PIPE => "Joins burning furnaces, blast furnaces and smokers to Kappa Boilers, which they heat for nothing, and boilers to Moisture Turbines",
        TURBINE => "Turns a Kappa Boiler's steam into power (beside it or on gas pipes). Each side in water gives a little power too, 7% more for each other turbine in water joined to it",
        WRENCH => "On a pipe's end: giving, pulling or disconnected. Sneak + right-click any block's face: its face menu (no pipes, auto-empty, fill, what it takes, set items)",
        faces::UNIVERSAL => "Power from a Universal Controller's racks to every block it touches (turn it off in a face's wrench menu). Never pulls items: a terminal on it shows the racks' items, and a face's wrench menu sends them. Carries nothing without a controller",
        faces::CONTROLLER => "Network Cables go into its dark gold port (back), both ways: cell racks give power, drive racks items. Energy pipes go into its gold port (top), in only. Universal pipes join its teal faces",
        faces::CONNECTOR => "The far end of a Faith Shrine's network: its controllers' power and items, for the Universal Pipes on its red faces. Its gold port (top) gives power out to energy pipes. The orange port (back) is for tanks to come",
        shrine::FAITH_POINT => "Crafts the Faith Shrine. Made from a Max Doll Point used on your Faith Altar, for 100 ☆E. Faith over what your pool holds comes back as these: one for every 1,000 ☆E",
        "kappa_tech:basic_pipe_upgrade" => "Use it on a pulling pipe end: 16,384 FE a tick, 16 items every 10 ticks",
        "kappa_tech:improved_pipe_upgrade" => "Use it on a pulling pipe end: 32,768 FE a tick, 16 items every 5 ticks",
        "kappa_tech:advanced_pipe_upgrade" => "Use it on a pulling pipe end: 65,536 FE a tick, 32 items every 5 ticks",
        "kappa_tech:ultimate_pipe_upgrade" => "Use it on a pulling pipe end: 131,072 FE a tick, 64 items a tick",
        "kappa_tech:infinity_pipe_upgrade" => "Use it on a pulling pipe end: all the power and 4,096 items a tick. Creative only",
        terminal::TERMINAL => "Shows every container its Network Cables reach (and those beside it) as one store: search, sort, take and put away, and craft from it. JEI's + fills the grid from it. Runs on power: a charge slot, an energy furnace and an anvil beside the grid",
        terminal::CABLE => "Joins chests and other containers to a Kappa Terminal",
        "kappa_tech:iron_chest" => "54 slots. Upgrade it in place with an Iron to Gold Chest Upgrade",
        "kappa_tech:gold_chest" => "81 slots. Upgrade it in place with a Gold to Diamond Chest Upgrade",
        "kappa_tech:diamond_chest" => "108 slots. Upgrade it in place with a Diamond to Obsidian Chest Upgrade",
        "kappa_tech:obsidian_chest" => "108 slots, and stands up to explosions. Upgrade it in place with an Obsidian to Netherite Chest Upgrade",
        "kappa_tech:netherite_chest" => "108 slots, and stands up to explosions",
        shrine::SHRINE => "Joins far Universal Controllers and Connectors by Faith Energy",
        "kappa_tech:wood_to_iron_chest_upgrade" => "Use it on a wooden chest: it becomes an Iron Chest, its items kept. Two make a double chest (sneak: a single one)",
        "kappa_tech:iron_to_gold_chest_upgrade" => "Use it on an Iron Chest: it becomes a Gold Chest, its items kept. Two make a double chest (sneak: a single one)",
        "kappa_tech:gold_to_diamond_chest_upgrade" => "Use it on a Gold Chest: it becomes a Diamond Chest, its items kept. Two make a double chest (sneak: a single one)",
        "kappa_tech:diamond_to_obsidian_chest_upgrade" => "Use it on a Diamond Chest: it becomes an Obsidian Chest, its items kept. Two make a double chest (sneak: a single one)",
        "kappa_tech:netherite_chest_upgrade" => "Use it on an Obsidian Chest: it becomes a Netherite Chest, its items kept. Two make a double chest (sneak: a single one)",
        hearts::HEART => "Your heart holds your Virtual Experience and Point Energy",
        "kappa_tech:remote_controller" => "Use it on your Nitori Doll, or anywhere within 64 blocks of her: you drive her. Sneak to let go",
        "kappa_tech:remote_receiver" => "Goes in a Nitori Doll's extension row: she answers your Remote Controller",
        "kappa_tech:camera_extension" => "Goes beside her Remote Receiver: you see through her eyes while you drive her",
        machines::UPGRADED_WRENCH => "Nitori's wrench: fires danmaku on FE and calls three cells round what it hits",
        gadget::GADGET => "Builds the block you pick in many shapes at once, as far as 32 blocks away",
        pe_apple::PE_APPLE => "Eat it to turn 3 VEXP into PE for your heart: 3 for the smallest heart, more for bigger ones. You need 3 VEXP to eat it",
        _ => return None,
    })
}

const TOOLTIP_ITEMS: &[&str] = &[
    pe_apple::PE_APPLE,
    "kappa_tech:pe_generator_recharge",
    "kappa_tech:pe_generator_balanced",
    "kappa_tech:pe_generator_capacity",
    MAX_PE_GENERATOR,
    hearts::HEART,
    gadget::GADGET,
    "kappa_tech:remote_controller",
    "kappa_tech:remote_receiver",
    "kappa_tech:camera_extension",
    guide::GUIDE,
    server::SERVER,
    shrine::SHRINE,
    FAIRY_JAR,
    JAR_OF_FAIRY,
    BLOOM,
    FAIRY_MILK,
    NECTAR,
    EXTRACTOR,
    BOILER,
    TURBINE,
    CELL,
    UPGRADED_CELL,
    GIGA_CELL,
    machines::CREATIVE_CELL,
    machines::INFINITE_CELL,
    SOLAR,
    WIND,
    GIGA_ALLOY,
    CHARGER,
    ENERGY_PIPE,
    ITEM_PIPE,
    GAS_PIPE,
    WRENCH,
    machines::UPGRADED_WRENCH,
    "kappa_tech:basic_pipe_upgrade",
    "kappa_tech:improved_pipe_upgrade",
    "kappa_tech:advanced_pipe_upgrade",
    "kappa_tech:ultimate_pipe_upgrade",
    "kappa_tech:infinity_pipe_upgrade",
    infuser::INFUSER,
    converter::CONVERTER,
    infuser::KAPPA_ALLOY,
    infuser::UPGRADED_ALLOY,
    terminal::TERMINAL,
    terminal::CABLE,
    faces::UNIVERSAL,
    faces::CONTROLLER,
    faces::CONNECTOR,
    "kappa_tech:iron_chest",
    "kappa_tech:gold_chest",
    "kappa_tech:diamond_chest",
    "kappa_tech:obsidian_chest",
    "kappa_tech:netherite_chest",
    "kappa_tech:wood_to_iron_chest_upgrade",
    "kappa_tech:iron_to_gold_chest_upgrade",
    "kappa_tech:gold_to_diamond_chest_upgrade",
    "kappa_tech:diamond_to_obsidian_chest_upgrade",
    "kappa_tech:netherite_chest_upgrade",
];

// ---- The store ----

/// The open world's machines: its file, them, and whether they changed since saved.
static STORE: LazyLock<Mutex<Option<(PathBuf, Store, bool)>>> = LazyLock::new(Default::default);
/// What the chargers file last said, so it is written only when it changes.
static CHARGERS: LazyLock<Mutex<String>> = LazyLock::new(Default::default);
/// Server ticks counted since the game started.
static TICKS: AtomicU64 = AtomicU64::new(0);

/// Server ticks counted since the game started.
pub(crate) fn ticks() -> u64 {
    TICKS.load(Ordering::Relaxed)
}

pub(crate) fn folder(host: &dyn ServerHost) -> Option<PathBuf> {
    Some(host.world_dir()?.join(NS))
}

pub(crate) fn write(path: &PathBuf, text: &str) {
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let _ = std::fs::write(path, text);
}

/// Runs `f` on the open world's machines, loading them first when another world's are loaded.
/// Saved at once when `f` says so.
/// A machine at `pos` the store doesn't know yet, taken in: the level is the one whose block there
/// is this machine.
pub(crate) fn take_in(host: &dyn ServerHost, kind: Kind, pos: [i32; 3]) {
    let known = with_store(host, |s| (s.machines.iter().any(|m| m.kind == kind && m.pos == pos), false)).unwrap_or(true);
    if known {
        return;
    }
    let Some(dim) = host
        .levels()
        .list_levels()
        .into_iter()
        .find(|&l| is_loaded_at(host, l, pos) && block_at(host, l, pos).as_deref() == Some(kind.block()))
        .map(|l| l.dimension_id().to_owned())
    else {
        return;
    };
    with_store(host, |s| {
        s.at(kind, &dim, pos);
        ((), true)
    });
}

pub(crate) fn with_store<R>(host: &dyn ServerHost, f: impl FnOnce(&mut Store) -> (R, bool)) -> Option<R> {
    let path = folder(host)?.join("machines.tsv");
    let mut guard = STORE.lock().ok()?;
    if guard.as_ref().is_none_or(|(p, _, _)| *p != path) {
        let text = std::fs::read_to_string(&path).unwrap_or_default();
        *guard = Some((path.clone(), Store::decode(&text), false));
    }
    let (_, store, dirty) = guard.as_mut()?;
    let (result, now) = f(store);
    if now {
        write(&path, &store.encode());
        *dirty = false;
    }
    Some(result)
}

static LAST_CLICK: LazyLock<Mutex<HashMap<u128, Instant>>> = LazyLock::new(Default::default);
const CLICK_GAP: Duration = Duration::from_millis(250);

/// Both hands' clicks arrive: only the first of a quick pair counts.
pub(crate) fn fresh_click(player: u128) -> bool {
    let Ok(mut clicks) = LAST_CLICK.lock() else { return true };
    let now = Instant::now();
    let fresh = clicks.get(&player).is_none_or(|at| now.duration_since(*at) >= CLICK_GAP);
    clicks.insert(player, now);
    fresh
}

fn middle(pos: [i32; 3]) -> [f64; 3] {
    pos.map(|v| f64::from(v) + 0.5)
}

pub(crate) fn stack_of(host: &dyn Host, item: &str) -> Option<ItemStack> {
    let key = host.item_key(&mod_api::Identifier::parse(item).ok()?)?;
    ItemStack::new(key, 1)
}

/// Whether the chunk holding `pos` is loaded (the host finds only loaded chunks).
pub(crate) fn is_loaded_at(host: &dyn ServerHost, level: LevelRef, pos: [i32; 3]) -> bool {
    host.chunk(level, [pos[0] >> 4, pos[2] >> 4]).is_some()
}

/// The levels players are in.
pub(crate) fn levels_played(host: &dyn ServerHost) -> Vec<LevelRef> {
    let mut levels: Vec<LevelRef> = Vec::new();
    for p in host.players().server_players() {
        if let Some(level) = p.level(host)
            && !levels.iter().any(|l| l.dimension_id() == level.dimension_id())
        {
            levels.push(level);
        }
    }
    levels
}

pub(crate) fn block_at(host: &dyn ServerHost, level: LevelRef, pos: [i32; 3]) -> Option<String> {
    Some(level.block(host, pos)?.id(host))
}

/// `count` of `item` (an item id, or a jar code: see [`fairies::jar_code`]) sent down the item
/// pipes beside the block at `pos`, and what they don't take dropped on top of it.
fn drop_on(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], item: &str, count: u32) {
    let at = middle(pos);
    let dimension = level.dimension_id().to_owned();
    let mut stacks = Vec::new();
    if fairies::parse_jar(item).is_some() {
        stacks.extend((0..count).filter_map(|_| jars::stack_of_code(host, item)));
    } else if let Some(mut stack) = stack_of(host, item)
        && stack.set_count(count.max(1)).is_ok()
    {
        stacks.push(stack);
    }
    for stack in stacks {
        if let Some(rest) = pipes::deliver(host, level, &dimension, pos, stack) {
            let _ = level.spawn_item(host, at[0], at[1] + 0.6, at[2], rest, 10);
        }
    }
}

/// `stack` dropped on top of the block at `pos`.
pub(crate) fn drop_stack(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], stack: ItemStack) {
    let at = middle(pos);
    let _ = level.spawn_item(host, at[0], at[1] + 0.6, at[2], stack, 10);
}

fn sound(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], sound: &str, volume: f32, pitch: f32) {
    level.play_sound(host, sound, middle(pos), SoundSource::Blocks, volume, pitch);
}

/// Takes one `item` from the acting player's main hand: whether it was there to take. Creative
/// players keep theirs.
/// A block's slots made their full number before the mod opens its menu. The game sizes a mod
/// container's list only when it opens the menu itself; a block never filled has none, and opened
/// by the mod its menu would show the player's own inventory in the block's rows.
pub(crate) fn ensure_slots(host: &mut dyn ServerHost, entity: mod_api::BlockEntityRef, slots: usize) {
    let Some(last) = slots.checked_sub(1) else { return };
    let last = last as u32;
    if let Ok(Some(_)) = entity.item_slot(&*host, last) {
        return;
    }
    let Some(stick) = stack_of(&*host, "minecraft:stick") else { return };
    let _ = host.transaction(|host, tx| {
        if !matches!(entity.set_item_slot(host, tx, last, Some(stick.clone())), Ok(true)) {
            return Err(());
        }
        entity.set_item_slot(host, tx, last, None).map(|_| ()).map_err(|_| ())
    });
}

pub(crate) fn take_from_hand(host: &mut dyn ServerHost, player: u128, hand: Hand) -> bool {
    let place = ItemPlace::PlayerHand { player, hand };
    let Some(stack) = place.stack(host) else { return false };
    if host.player(player).and_then(|p| p.has_infinite_materials(host)) == Some(true) {
        return true;
    }
    let resource = ItemResource::of(&stack);
    host.transaction(|host, tx| Ok::<_, ()>(place.extract(host, tx, &resource, 1) == 1)).unwrap_or(false)
}

/// Hands one `item` to `player`, into the first room; dropped at their feet when there is none.
pub(crate) fn give(host: &mut dyn ServerHost, player: u128, item: &str) {
    let Some(stack) = stack_of(host, item) else { return };
    let resource = ItemResource::of(&stack);
    let given = host
        .transaction(|host, tx| {
            for existing in [true, false] {
                for slot in 0..36 {
                    let place = ItemPlace::PlayerSlot { player, slot };
                    let fits = match place.stack(host) {
                        Some(now) => existing && resource.matches(&now),
                        None => !existing,
                    };
                    if fits && place.insert(host, tx, &resource, 1) == 1 {
                        return Ok::<_, ()>(true);
                    }
                }
            }
            Ok(false)
        })
        .unwrap_or(false);
    if given {
        return;
    }
    let Some(p) = host.player(player) else { return };
    let (Some(level), Some(at)) = (p.level(host), p.entity().position(host)) else { return };
    let _ = level.spawn_item(host, at[0], at[1] + 0.5, at[2], stack, 0);
}

fn action_bar(host: &mut dyn ServerHost, player: u128, line: impl Into<String>) {
    if let Some(p) = host.player(player) {
        let _ = p.action_bar(host, Text::literal(line.into()));
    }
}

/// The Alice dolls near the charger at `pos`.
fn dolls_near(host: &dyn ServerHost, level: LevelRef, pos: [i32; 3]) -> u32 {
    let mut n = 0;
    for e in level.all_entities(host).unwrap_or_default() {
        let Some(at) = e.position(host) else { continue };
        if !near_charger(pos, at) {
            continue;
        }
        let Some(kind) = e.kind(host).map(|k| k.id(host)) else { continue };
        if !DOLL_KINDS.contains(&kind.as_str()) {
            continue;
        }
        if e.tags(host).is_some_and(|t| t.iter().any(|t| t.starts_with(DOLL_OWNER_TAG))) {
            n += 1;
        }
    }
    n
}

// ---- A second of the machines ----

const SIDES: [[i32; 3]; 6] = [[1, 0, 0], [-1, 0, 0], [0, 1, 0], [0, -1, 0], [0, 0, 1], [0, 0, -1]];

/// Once a second: machines touching known ones are taken in (so a battery placed by a boiler
/// needs no click), every machine in a loaded chunk works, power flows between the ones that
/// touch, and the chargers look after the dolls near them. A machine whose block is gone is
/// forgotten, and what was waiting in it dropped. Saved every five seconds.
fn second(host: &mut dyn ServerHost) {
    let Some(dir) = folder(host) else { return };
    let path = dir.join("machines.tsv");
    let Ok(mut guard) = STORE.lock() else { return };
    if guard.as_ref().is_none_or(|(p, _, _)| *p != path) {
        let text = std::fs::read_to_string(&path).unwrap_or_default();
        *guard = Some((path.clone(), Store::decode(&text), false));
    }
    let Some((_, store, dirty)) = guard.as_mut() else { return };
    if store.machines.is_empty() {
        drop(guard);
        write_chargers(&dir, String::new());
        return;
    }
    let mut levels: HashMap<String, LevelRef> = HashMap::new();
    let mut level_of = |host: &dyn ServerHost, dim: &str| -> Option<LevelRef> {
        if let Some(l) = levels.get(dim) {
            return Some(*l);
        }
        let l = host.level(dim)?;
        levels.insert(dim.to_owned(), l);
        Some(l)
    };
    // New neighbours.
    let known: HashSet<(String, [i32; 3])> = store.machines.iter().map(|m| (m.dimension.clone(), m.pos)).collect();
    let mut found = Vec::new();
    for (dim, pos) in &known {
        let Some(level) = level_of(host, dim) else { continue };
        for d in SIDES {
            let q = [pos[0] + d[0], pos[1] + d[1], pos[2] + d[2]];
            if known.contains(&(dim.clone(), q)) || !is_loaded_at(host, level, q) {
                continue;
            }
            if let Some(kind) = block_at(host, level, q).as_deref().and_then(Kind::of_block) {
                found.push((kind, dim.clone(), q));
            }
        }
    }
    for (kind, dim, q) in found {
        if store.find(&dim, q).is_none() {
            store.at(kind, &dim, q);
            *dirty = true;
        }
    }
    // Which are loaded, and which are gone.
    let mut loaded = Vec::new();
    let mut gone = Vec::new();
    for (i, m) in store.machines.iter().enumerate() {
        let Some(level) = level_of(host, &m.dimension) else { continue };
        if !is_loaded_at(host, level, m.pos) {
            continue;
        }
        if block_at(host, level, m.pos).as_deref() == Some(m.kind.block()) {
            loaded.push(i);
        } else {
            gone.push(i);
        }
    }
    // The boilers' heat from furnaces on gas pipes, and the milk of a Fairy Jar on top of one.
    let now = TICKS.load(Ordering::Relaxed) / 20;
    for &i in &loaded {
        if store.machines[i].kind != Kind::Boiler {
            continue;
        }
        let (dim, pos) = (store.machines[i].dimension.clone(), store.machines[i].pos);
        let Some(level) = level_of(host, &dim) else { continue };
        store.machines[i].warmth = pipes::furnace_warmth(host, level, pos);
        let above = [pos[0], pos[1] + 1, pos[2]];
        if block_at(host, level, above).as_deref() != Some(jars::JAR_BLOCK) {
            continue;
        }
        let Some((fairy, count)) = host.block_entity(level, above).and_then(|e| e.data(host)).as_ref().and_then(jars::fairies_in)
        else {
            continue;
        };
        let (milk, secs) = fairies::milking(fairy, count);
        if now % u64::from(secs.max(1)) == 0 {
            let m = &mut store.machines[i];
            let mut took = false;
            for _ in 0..milk {
                if !m.insert(FAIRY_MILK) {
                    break;
                }
                took = true;
            }
            if took {
                jars::milked(host, level, above, fairy, count);
            }
            *dirty = true;
        }
    }
    // The turbines: the water beside them, and steam from the boilers beside them or on their gas
    // pipes.
    for &i in &loaded {
        if store.machines[i].kind != Kind::Turbine {
            continue;
        }
        let (dim, pos) = (store.machines[i].dimension.clone(), store.machines[i].pos);
        let Some(level) = level_of(host, &dim) else { continue };
        store.machines[i].water = pipes::water_beside(host, level, pos);
        for q in pipes::steam_sources(host, level, pos) {
            let Some(j) = store.find(&dim, q) else { continue };
            let n = store.machines[j].steam.min(store.machines[i].steam_room());
            if n > 0 {
                store.machines[j].steam -= n;
                store.machines[i].steam += n;
                *dirty = true;
            }
        }
    }
    // Turbines in water joined side by side speed each other up: each counts its group.
    let wet: Vec<usize> = loaded.iter().copied().filter(|&i| store.machines[i].kind == Kind::Turbine && store.machines[i].water > 0).collect();
    let mut by_dim: HashMap<String, Vec<usize>> = HashMap::new();
    for &i in &wet {
        by_dim.entry(store.machines[i].dimension.clone()).or_default().push(i);
    }
    for group in by_dim.values() {
        let at: Vec<[i32; 3]> = group.iter().map(|&i| store.machines[i].pos).collect();
        for (&i, n) in group.iter().zip(machines::crowds(&at)) {
            store.machines[i].crowd = n;
        }
    }
    // The generators: sun on the solar ones, and wind for the wind ones by their height.
    for &i in &loaded {
        let kind = store.machines[i].kind;
        if !matches!(kind, Kind::Solar | Kind::Wind) {
            continue;
        }
        let (dim, pos) = (store.machines[i].dimension.clone(), store.machines[i].pos);
        let Some(level) = level_of(host, &dim) else { continue };
        let above = [pos[0], pos[1] + 1, pos[2]];
        let open = !matches!(dim.as_str(), "minecraft:the_nether" | "minecraft:the_end");
        store.machines[i].gain = match kind {
            Kind::Solar => solar_second(
                open && level.get_sky_darken(host).is_some_and(|d| d < 4),
                level.can_see_sky(host, above) == Some(true),
                level.is_raining(host) == Some(true),
            ),
            _ if open && wind::clear(host, level, pos) => wind_tick(pos[1]) * 20,
            _ => 0,
        };
        *dirty = true;
    }
    // Work.
    let mut drops: Vec<(String, [i32; 3], String)> = Vec::new();
    for &i in &loaded {
        let m = &mut store.machines[i];
        let was = (m.power, m.heat, m.made, m.steam, m.queue.len(), m.working.clone());
        for item in m.second() {
            drops.push((m.dimension.clone(), m.pos, item));
        }
        if was != (m.power, m.heat, m.made, m.steam, m.queue.len(), m.working.clone()) {
            *dirty = true;
        }
    }
    // The boilers and chargers, whose power goes out to and comes in from the blocks beside them
    // once the store is let go.
    let powered: Vec<(Kind, String, [i32; 3])> = loaded
        .iter()
        .map(|&i| &store.machines[i])
        .filter(|m| m.kind.makes_power() || m.kind == Kind::Charger)
        .map(|m| (m.kind, m.dimension.clone(), m.pos))
        .collect();
    if !powered.is_empty() {
        *dirty = true;
    }
    // The chargers.
    for &i in &loaded {
        if store.machines[i].kind != Kind::Charger {
            continue;
        }
        let (dim, pos) = (store.machines[i].dimension.clone(), store.machines[i].pos);
        let dolls = level_of(host, &dim).map_or(0, |level| dolls_near(host, level, pos));
        charge(&mut store.machines[i], dolls);
    }
    // The gone ones: what waited in them is dropped where they stood (from the back, so the
    // indices hold).
    for &i in gone.iter().rev() {
        let m = store.machines.remove(i);
        let mut items = m.queue;
        if m.kind == Kind::Extractor
            && let Some((item, _)) = m.working
        {
            items.push(item);
        }
        for item in items {
            drops.push((m.dimension.clone(), m.pos, item));
        }
        *dirty = true;
    }
    let chargers = store.chargers();
    if *dirty && TICKS.load(Ordering::Relaxed) % 100 < 20 {
        write(&path, &store.encode());
        *dirty = false;
    }
    drop(guard);
    write_chargers(&dir, chargers);
    for (kind, dim, pos) in powered {
        let Some(level) = level_of(host, &dim) else { continue };
        if kind.makes_power() {
            pipes::boiler_out(host, level, &dim, pos);
        }
        if matches!(kind, Kind::Boiler | Kind::Charger) {
            pipes::machine_in(host, level, &dim, pos);
        }
    }
    // The same items from the same machine drop as one stack (a jar's milk).
    let mut grouped: Vec<((String, [i32; 3], String), u32)> = Vec::new();
    for d in drops {
        match grouped.iter_mut().find(|(g, _)| *g == d) {
            Some((_, n)) => *n += 1,
            None => grouped.push((d, 1)),
        }
    }
    for ((dim, pos, item), count) in grouped {
        let Some(level) = level_of(host, &dim) else { continue };
        drop_on(host, level, pos, &item, count);
        match item.as_str() {
            FAIRY_MILK => sound(host, level, pos, "minecraft:entity.cow.milk", 0.8, 1.4),
            NECTAR => sound(host, level, pos, "minecraft:block.honey_block.slide", 0.8, 1.2),
            _ => {}
        }
    }
}

fn write_chargers(dir: &std::path::Path, chargers: String) {
    if let Ok(mut last) = CHARGERS.lock()
        && *last != chargers
    {
        write(&dir.join("chargers.tsv"), &chargers);
        *last = chargers;
    }
}

/// A right-click on a machine: what the hand holds goes in, or, with an empty hand, how it is.
fn click_machine(host: &mut dyn ServerHost, event: &mut RightClickBlockEvent<'_>) -> Flow {
    let click = event.click;
    let Some(player) = host.player(click.player) else { return Flow::Continue };
    let Some(level) = player.level(host) else { return Flow::Continue };
    let Some(kind) = block_at(host, level, click.pos).as_deref().and_then(Kind::of_block) else { return Flow::Continue };
    // A jar of fairies goes in as its jar code, so its fairies come back out with it.
    let held = click.stack.map(|s| jars::code_of(host, s).unwrap_or_else(|| s.item().id(host)));
    let sneaking = player.is_secondary_use_active(host) == Some(true);
    if sneaking && held.is_some() {
        // Sneaking with something in hand places it against the machine, as with any block.
        return Flow::Continue;
    }
    *event.cancellation_result = InteractionResult::SuccessServer;
    if !fresh_click(click.player) {
        return Flow::Cancel;
    }
    let (dimension, pos, uuid) = (level.dimension_id().to_owned(), click.pos, click.player);
    let Some(item) = held else {
        // An empty hand opens its screen (the machine is put in the store first, so it shows).
        let _ = with_store(host, |s| {
            s.at(kind, &dimension, pos);
            ((), false)
        });
        // A machine set down before machines had screens has no block entity: it is set down
        // again where it stands (its numbers are kept by place), so its screen opens.
        if host.block_entity(level, pos).is_none()
            && let Some(state) = level.block_state(host, pos)
            && let Some(air) = host.block_state_id("minecraft:air")
        {
            let quiet = mod_api::BlockUpdateFlags::KNOWN_SHAPE | mod_api::BlockUpdateFlags::SUPPRESS_DROPS;
            let _ = level.set_block(host, pos, air, quiet);
            let _ = level.set_block(host, pos, state, quiet | mod_api::BlockUpdateFlags::CLIENTS);
        }
        match host.block_entity(level, pos) {
            Some(entity) => {
                ensure_slots(host, entity, screens::container(kind).slots);
                let _ = player.open_menu(host, entity);
            }
            None => {
                if let Some(status) = with_store(host, |s| {
                    let i = s.at(kind, &dimension, pos);
                    (s.machines[i].status(), false)
                }) {
                    action_bar(host, uuid, status);
                }
            }
        }
        return Flow::Cancel;
    };
    let accepts = with_store(host, |s| {
        let i = s.at(kind, &dimension, pos);
        (s.machines[i].accepts(&item), false)
    });
    if accepts != Some(true) {
        if matches!(kind, Kind::Extractor | Kind::Boiler) {
            let why = match kind {
                Kind::Extractor if extract(&item).is_some() => "The Kappa Extractor is full",
                Kind::Extractor => "The Kappa Extractor takes Jars of Fairies and Gensokyo Blooms",
                _ if boil(&item).is_some() => "The Kappa Boiler is full",
                _ if heat_of(&item).is_some() => "The Kappa Boiler is as hot as it gets",
                _ => "The Kappa Boiler takes Fairy Milk, Bloom Nectar, lava buckets and fire charges",
            };
            action_bar(host, uuid, why);
            return Flow::Cancel;
        }
        // Chargers and turbines take nothing: the click shows what they are doing.
        if let Some(status) = with_store(host, |s| {
            let i = s.at(kind, &dimension, pos);
            (s.machines[i].status(), false)
        }) {
            action_bar(host, uuid, status);
        }
        return Flow::Cancel;
    }
    if !take_from_hand(host, uuid, click.hand) {
        return Flow::Cancel;
    }
    with_store(host, |s| {
        let i = s.at(kind, &dimension, pos);
        s.machines[i].insert(&item);
        ((), true)
    });
    if item == LAVA_BUCKET {
        give(host, uuid, "minecraft:bucket");
    }
    let s = if heat_of(&item).is_some() { "minecraft:item.firecharge.use" } else { "minecraft:block.piston.extend" };
    sound(host, level, pos, s, 0.6, 1.3);
    Flow::Cancel
}

/// The tooltips of this mod's items and machines.
struct Tooltips;

impl ItemPart for Tooltips {
    fn item_subscribed(&self) -> &'static [Option<mod_api::HookId>] {
        &[Some(mod_api::HookId::Tooltip)]
    }
    fn tooltip(&self, host: &dyn ClientHost, event: &mut TooltipEvent<'_>) {
        let id = event.stack.item().id(host);
        if id == JAR_OF_FAIRY
            && let Some((fairy, count)) = jars::jar_fairies(host, event.stack)
        {
            for line in fairies::jar_lines(fairy, count, jars::calm(event.stack)) {
                event.lines.push((Text::literal(line), u32::MAX));
            }
            return;
        }
        if id == gadget::GADGET {
            for line in gadget::item_lines(event.stack) {
                event.lines.push((Text::literal(line), u32::MAX));
            }
            return;
        }
        if id == machines::UPGRADED_WRENCH {
            for line in wrench::item_lines(event.stack) {
                event.lines.push((Text::literal(line), u32::MAX));
            }
            return;
        }
        if id == shrine::SHRINE {
            for line in shrine_net::item_lines() {
                event.lines.push((Text::literal(line), u32::MAX));
            }
            return;
        }
        if let Some(lines) = pe_lines(&id, event.stack) {
            for line in lines {
                event.lines.push((Text::literal(line), u32::MAX));
            }
            return;
        }
        if let Some(d) = drive::drive(&id) {
            let held = drive::contents(host, event.stack);
            for line in drive::item_lines(d, drive::total(&held), held.len()) {
                event.lines.push((Text::literal(line), u32::MAX));
            }
            return;
        }
        if let Some((tier, energy)) = cell::stack_energy(host, event.stack) {
            for line in cell::item_lines(tier, energy) {
                event.lines.push((Text::literal(line), u32::MAX));
            }
            return;
        }
        if let Some(line) = tooltip_for(&id) {
            event.lines.push((Text::literal(format!("§7{line}")), u32::MAX));
        }
    }
}

/// The Building Gadget's right-click and its energy bar.
struct GadgetPart;

impl ItemPart for GadgetPart {
    fn item_subscribed(&self) -> &'static [Option<mod_api::HookId>] {
        &[Some(mod_api::HookId::UseItem), Some(mod_api::HookId::ItemBar)]
    }
    fn use_item(&self, host: HostSide<'_>, event: &mut mod_api::UseItemEvent<'_>) -> Option<InteractionResult> {
        match host {
            HostSide::Server(host) => {
                gadget::use_gadget(host, event.player);
                Some(InteractionResult::SuccessServer)
            }
            _ => Some(InteractionResult::Success),
        }
    }
    fn item_bar(&self, _: &dyn ClientHost, event: &mut mod_api::ItemBarEvent<'_>) {
        *event.bar = gadget::bar(event.stack);
    }
}

/// The Kappa Guide's right-click: its book, on the client.
struct GuidePart;

impl ItemPart for GuidePart {
    fn item_subscribed(&self) -> &'static [Option<mod_api::HookId>] {
        &[Some(mod_api::HookId::UseItem)]
    }
    fn use_item(&self, host: HostSide<'_>, _: &mut mod_api::UseItemEvent<'_>) -> Option<InteractionResult> {
        match host {
            HostSide::Client(host) => {
                guide_book::open(host);
                Some(InteractionResult::Success)
            }
            HostSide::Server(_) => Some(InteractionResult::SuccessServer),
        }
    }
}

/// The Kappa Terminal's payloads: its items to the client, its clicks to the server.
struct TerminalPacket(&'static str);

impl mod_api::IPayloadHandler for TerminalPacket {
    fn handle(&self, bytes: mod_api::PayloadBytes, context: &mut dyn mod_api::IPayloadContext) -> Result<(), mod_api::PayloadHandleError> {
        if self.0 == gadget::KEY_PAYLOAD {
            if let Ok(player) = context.player() {
                gadget::receive_key(player.uuid(), &bytes.0);
            }
        } else if self.0 == terminal::ACT_PAYLOAD {
            if let Ok(player) = context.player() {
                terminal::receive_act(player.uuid(), &bytes.0);
            }
        } else if self.0 == terminal::ENERGY_PAYLOAD {
            if context.client_host().is_ok() {
                terminal::receive_energy(&bytes.0);
            }
        } else if self.0 == terminal::TABS_PAYLOAD {
            if context.client_host().is_ok() {
                terminal::receive_tabs(&bytes.0);
            }
        } else if self.0 == face_screen::ACT_PAYLOAD {
            if let Ok(player) = context.player() {
                faces::receive_act(player.uuid(), &bytes.0);
            }
        } else if self.0 == face_screen::VIEW_PAYLOAD {
            if context.client_host().is_ok() {
                face_screen::receive_view(&bytes.0);
            }
        } else if self.0 == shrine_screen::ACT_PAYLOAD {
            if let Ok(player) = context.player() {
                shrine_net::receive_act(player.uuid(), &bytes.0);
            }
        } else if self.0 == shrine_screen::VIEW_PAYLOAD {
            if context.client_host().is_ok() {
                shrine_screen::receive_view(&bytes.0);
            }
        } else if self.0 == altar_screen::ACT_PAYLOAD {
            if let Ok(player) = context.player() {
                shrine::receive_act(player.uuid(), &bytes.0);
            }
        } else if self.0 == altar_screen::VIEW_PAYLOAD {
            if context.client_host().is_ok() {
                altar_screen::receive_view(&bytes.0);
            }
        } else if self.0 == energies::PAYLOAD {
            if context.client_host().is_ok() {
                energies::receive(&bytes.0);
            }
        } else if context.client_host().is_ok() {
            terminal::receive_items(&bytes.0);
        }
        Ok(())
    }
}

#[mod_api::horizon_mod]
impl mod_api::Hooks for Mod {
    /// The creative tab's full cell is a Giga Kappa Cell already charged, right after the empty
    /// one; the old Creative Kappa Cell is kept for worlds that have one, but not offered.
    fn build_creative_mode_tab_contents(&self, host: &mut dyn mod_api::ClientHost, event: &mut mod_api::BuildCreativeModeTabContentsEvent<'_>) {
        if !event.tab.starts_with("kappa_tech:") {
            return;
        }
        let h: &dyn mod_api::Host = &*host;
        event.items.retain(|s| s.item().id(h) != machines::CREATIVE_CELL);
        let Some(tier) = cell::tier(GIGA_CELL) else { return };
        let Some(full) = cell::cell_stack(h, tier, tier.capacity) else { return };
        match event.items.iter().position(|s| s.item().id(h) == GIGA_CELL) {
            Some(i) => event.items.insert(i + 1, full),
            None => event.items.push(full),
        }
    }

    fn register(&self, r: &mut dyn Registrar, _: &RegistrationContext) {
        for id in TOOLTIP_ITEMS {
            let key = r.item_key(id);
            r.item_part(key, Tooltips);
        }
        // The Building Gadget: its use and bar, its FE for chargers, and its keys.
        let gadget_key = r.item_key(gadget::GADGET);
        r.item_part(gadget_key, GadgetPart);
        let jar_key = r.item_key(JAR_OF_FAIRY);
        r.item_part(jar_key, jars::Pacify);
        let wrench_key = r.item_key(machines::UPGRADED_WRENCH);
        r.item_part(wrench_key, wrench::WrenchPart);
        r.item_capability(&mod_api::ITEM_ENERGY, machines::UPGRADED_WRENCH, |_, place| {
            wrench::WrenchEnergy::new(place.clone()).map(|h| Box::new(h) as Box<dyn mod_api::EnergyHandler>)
        });
        let guide_key = r.item_key(guide::GUIDE);
        r.item_part(guide_key, GuidePart);
        r.item_capability(&mod_api::ITEM_ENERGY, gadget::GADGET, |_, place| {
            gadget::GadgetEnergy::new(place.clone()).map(|h| Box::new(h) as Box<dyn mod_api::EnergyHandler>)
        });
        for (id, key, label) in gadget::KEYS {
            r.register_key_mapping(
                mod_api::KeyRegistration::new(id, key).label(label).context(mod_api::KeyConflictContext::InGame),
            );
        }
        let jar = r.block_entity_type("fairy_jar_block").blocks(&[jars::JAR_BLOCK]).build();
        let _ = r.block_entity_part(&jar, jars::JarPart);
        // The Kappa Cells: the game's energy buffer, and a menu that shows it.
        for tier in &cell::TIERS {
            let name = tier.block.trim_start_matches("kappa_tech:");
            let cell_type = r.block_entity_type(name).blocks(&[tier.block]).build();
            let _ = r.block_entity_part(&cell_type, cell::CellPart);
            let cell_block = r.block_key(tier.block);
            r.block_container(&cell_block, tier.container());
            if tier.infinite {
                r.block_capability(&mod_api::ENERGY, &cell_block, |_, _, _, _| {
                    Some(Box::new(cell::InfiniteEnergy) as Box<dyn mod_api::EnergyHandler>)
                });
                r.item_capability(&mod_api::ITEM_ENERGY, tier.block, |_, _| {
                    Some(Box::new(cell::InfiniteEnergy) as Box<dyn mod_api::EnergyHandler>)
                });
                continue;
            }
            r.block_energy(&cell_block, tier.buffer());
            // A cell item's energy, for other mods' battery slots and chargers.
            r.item_capability(&mod_api::ITEM_ENERGY, tier.block, move |_, place| {
                cell::CellItemEnergy::new(place.clone(), tier).map(|h| Box::new(h) as Box<dyn mod_api::EnergyHandler>)
            });
        }
        // The Kappa Server: its cells in the lowest block, its power on every side of all three.
        let server_type = r.block_entity_type("kappa_server").blocks(&[server::SERVER]).build();
        let _ = r.block_entity_part(&server_type, server::ServerPart);
        for id in [server::SERVER, server::UPPER] {
            let block = r.block_key(id);
            // The entity part already supplies BlockPart on the base.
            if id == server::UPPER { r.block_part(block.clone(), server::ServerPart); }
            r.block_capability(&mod_api::ENERGY, &block, |host, side, _, _| {
                server::ServerEnergy::new(host, side.level, side.pos).map(|h| Box::new(h) as Box<dyn mod_api::EnergyHandler>)
            });
            // A server of drives alone is an item store; one of cells is none, as before.
            r.block_capability_before_game(&mod_api::ITEMS, &block, |host, side, _, _| {
                server::DriveStore::new(host, side.level, side.pos)
                    .map(|h| Box::new(h) as Box<dyn mod_api::ResourceHandler<mod_api::ItemResource>>)
            });
        }
        let server_block = r.block_key(server::SERVER);
        r.block_container(&server_block, server::container());
        r.menu_part(server::SERVER, server::SlotRules);
        // The pipes' arms, to any block they can use.
        for id in [ENERGY_PIPE, ITEM_PIPE, GAS_PIPE, terminal::CABLE, faces::UNIVERSAL] {
            let block = r.block_key(id);
            r.block_part(block, pipes::PipePart);
        }
        // The Wind Generator: its tower and turning blades drawn by its block entity.
        let wind_type = r.block_entity_type("wind_generator").blocks(&[WIND]).build();
        let _ = r.block_entity_part(&wind_type, wind::WindPart);
        let _ = pipes::PARTICLES.set([
            r.particle_key("minecraft:electric_spark"),
            r.particle_key("minecraft:portal"),
            r.particle_key("minecraft:smoke"),
        ]);
        // The machines' screens: a block entity each that shows its machine's numbers.
        for kind in screens::KINDS {
            let ty = if kind == Kind::Wind {
                wind_type.clone()
            } else {
                r.block_entity_type(kind.block().trim_start_matches("kappa_tech:")).blocks(&[kind.block()]).build()
            };
            let _ = r.block_entity_part(&ty, screens::MachineScreenPart);
            let block = r.block_key(kind.block());
            r.block_container(&block, screens::container(kind));
            if kind == Kind::Charger {
                // Its power as the game's energy: Nitori draws on it standing there.
                r.block_capability(&mod_api::ENERGY, &block, |_, side, _, _| {
                    let dimension = side.level.dimension_id().to_owned();
                    Some(Box::new(screens::ChargerEnergy { dimension, pos: side.pos }) as Box<dyn mod_api::EnergyHandler>)
                });
            }
        }
        // The Metallurgic Infuser: power and slots of the game's own, and a screen.
        let infuser_type = r.block_entity_type("metallurgic_infuser").blocks(&[infuser::INFUSER]).build();
        let _ = r.block_entity_part(&infuser_type, infuser::InfuserPart);
        let infuser_block = r.block_key(infuser::INFUSER);
        r.block_energy(&infuser_block, infuser::buffer());
        r.block_container(&infuser_block, infuser::container());
        // The VEXP Converter: likewise.
        let converter_type = r.block_entity_type("vexp_converter").blocks(&[converter::CONVERTER]).build();
        let _ = r.block_entity_part(&converter_type, converter::ConverterPart);
        let converter_block = r.block_key(converter::CONVERTER);
        r.block_energy(&converter_block, converter::buffer());
        r.block_container(&converter_block, converter::container());
        // Iron Chests' chests: the game's own slots, and a screen of their rows.
        for tier in chests::TIERS {
            let name = tier.block().trim_start_matches("kappa_tech:");
            let chest_type = r.block_entity_type(name).blocks(&[tier.block()]).build();
            let _ = r.block_entity_part(&chest_type, chests::ChestPart);
            let block = r.block_key(tier.block());
            r.block_container(&block, chests::container(tier, false));
            // Its double chest: the left block has the slots, and the right one leads to them.
            let name = tier.double().trim_start_matches("kappa_tech:");
            let double_type = r.block_entity_type(name).blocks(&[tier.double()]).build();
            let _ = r.block_entity_part(&double_type, chests::ChestPart);
            let double = r.block_key(tier.double());
            r.block_container(&double, chests::container(tier, true));
            let half = r.block_key(tier.half());
            r.block_part(half.clone(), chests::ChestPart);
            r.block_capability(&mod_api::ITEMS, &half, move |host, side, _, _| {
                chests::HalfStore::new(host, side.level, side.pos, tier)
                    .map(|h| Box::new(h) as Box<dyn mod_api::ResourceHandler<mod_api::ItemResource>>)
            });
        }
        // The Kappa Terminal: a crafting grid of the game's own, and the network's items drawn over
        // its screen, sent both ways by payload.
        let terminal_type = r.block_entity_type("kappa_terminal").blocks(&[terminal::TERMINAL]).build();
        let _ = r.block_entity_part(&terminal_type, terminal::TerminalPart);
        let terminal_block = r.block_key(terminal::TERMINAL);
        r.block_container(&terminal_block, terminal::container());
        for (_, menu, _) in terminal::MACHINES {
            r.menu_part(menu, terminal::MachineMenu);
        }
        r.block_energy(&terminal_block, terminal_tools::buffer());
        shrine_net::set_tickets(r.register_ticket_controller("faith_shrines", false));
        let mut handlers = r.payload_handlers();
        let payloads = handlers.registrar("1");
        payloads.optional().play_to_client(
            mod_api::PayloadId(terminal::ITEMS_PAYLOAD.into()),
            Some(std::sync::Arc::new(TerminalPacket(terminal::ITEMS_PAYLOAD))),
        );
        payloads.optional().play_to_client(
            mod_api::PayloadId(terminal::ENERGY_PAYLOAD.into()),
            Some(std::sync::Arc::new(TerminalPacket(terminal::ENERGY_PAYLOAD))),
        );
        payloads.optional().play_to_client(
            mod_api::PayloadId(terminal::TABS_PAYLOAD.into()),
            Some(std::sync::Arc::new(TerminalPacket(terminal::TABS_PAYLOAD))),
        );
        payloads.optional().play_to_client(
            mod_api::PayloadId(energies::PAYLOAD.into()),
            Some(std::sync::Arc::new(TerminalPacket(energies::PAYLOAD))),
        );
        payloads.optional().play_to_client(
            mod_api::PayloadId(shrine_screen::VIEW_PAYLOAD.into()),
            Some(std::sync::Arc::new(TerminalPacket(shrine_screen::VIEW_PAYLOAD))),
        );
        payloads.optional().play_to_server(
            mod_api::PayloadId(shrine_screen::ACT_PAYLOAD.into()),
            std::sync::Arc::new(TerminalPacket(shrine_screen::ACT_PAYLOAD)),
        );
        payloads.optional().play_to_client(
            mod_api::PayloadId(altar_screen::VIEW_PAYLOAD.into()),
            Some(std::sync::Arc::new(TerminalPacket(altar_screen::VIEW_PAYLOAD))),
        );
        payloads.optional().play_to_server(
            mod_api::PayloadId(altar_screen::ACT_PAYLOAD.into()),
            std::sync::Arc::new(TerminalPacket(altar_screen::ACT_PAYLOAD)),
        );
        payloads.optional().play_to_client(
            mod_api::PayloadId(face_screen::VIEW_PAYLOAD.into()),
            Some(std::sync::Arc::new(TerminalPacket(face_screen::VIEW_PAYLOAD))),
        );
        payloads.optional().play_to_server(
            mod_api::PayloadId(face_screen::ACT_PAYLOAD.into()),
            std::sync::Arc::new(TerminalPacket(face_screen::ACT_PAYLOAD)),
        );
        payloads.optional().play_to_server(
            mod_api::PayloadId(gadget::KEY_PAYLOAD.into()),
            std::sync::Arc::new(TerminalPacket(gadget::KEY_PAYLOAD)),
        );
        payloads.optional().play_to_server(
            mod_api::PayloadId(terminal::ACT_PAYLOAD.into()),
            std::sync::Arc::new(TerminalPacket(terminal::ACT_PAYLOAD)),
        );
    }

    /// On Peaceful, zombie horses don't spawn on their own at night: there is nothing for them to
    /// carry and nothing to fight. Spawn eggs and commands still make them.
    fn finalize_spawn(&self, _: &dyn mod_api::Host, event: &mut mod_api::FinalizeSpawnEvent<'_>) -> Flow {
        if event.kind == "minecraft:zombie_horse"
            && event.difficulty.base == 0
            && matches!(event.reason, mod_api::SpawnReason::Natural | mod_api::SpawnReason::ChunkGeneration)
        {
            event.spawn_cancelled = true;
        }
        Flow::Continue
    }

    fn entity_place(&self, _: &mut dyn ServerHost, event: &mut mod_api::EntityPlaceEvent) -> Flow {
        if let Some(placer) = event.placer {
            shrine::placed(placer.id(), [event.pos.x, event.pos.y, event.pos.z]);
        }
        Flow::Continue
    }

    fn right_click_block(&self, host: HostSide<'_>, event: &mut RightClickBlockEvent<'_>) -> Flow {
        let HostSide::Server(host) = host else { return Flow::Continue };
        if event.click.stack.is_some_and(|s| s.item().id(host) == gadget::GADGET) {
            gadget::use_gadget(host, event.click.player);
            *event.cancellation_result = InteractionResult::SuccessServer;
            return Flow::Cancel;
        }
        let handled = shrine_net::click_block(host, event.click).is_some()
            || hearts::click_block(host, event.click).is_some()
            || pipes::wrench_click(host, event.click).is_some()
            || pipes::upgrade_click(host, event.click).is_some()
            || server::click_block(host, event.click).is_some()
            || cell::click_block(host, event.click).is_some()
            || infuser::click_block(host, event.click).is_some()
            || converter::click_block(host, event.click).is_some()
            || chests::click_block(host, event.click).is_some()
            || terminal::click_block(host, event.click).is_some()
            || shrine::click_block(host, event.click).is_some()
            || jars::click_block(host, event.click).is_some();
        if handled {
            *event.cancellation_result = InteractionResult::SuccessServer;
            return Flow::Cancel;
        }
        click_machine(host, event)
    }

    fn entity_interact(&self, host: HostSide<'_>, event: &mut EntityInteractEvent<'_>) -> Option<InteractionResult> {
        let HostSide::Server(host) = host else { return None };
        jars::catch(host, event)
    }

    /// Every Kappa block drops itself, however it breaks.
    fn block_drops(&self, level: &dyn mod_api::LevelHost, event: &mut mod_api::BlockDropsEvent<'_>) -> Flow {
        drops::block_drops(level, event);
        Flow::Continue
    }

    fn break_block(&self, host: &mut dyn ServerHost, event: &mut BreakBlockEvent<'_>) -> Flow {
        let block = host.block_state_string(event.state).map(|s| s.split('[').next().unwrap_or_default().to_owned());
        match block.as_deref() {
            Some(jars::JAR_BLOCK) => jars::broken(host, event.pos),
            Some(b) if cell::tier(b).is_some() => cell::broken(host, event.pos),
            Some(b @ (server::SERVER | server::UPPER)) => server::broken(host, event.pos, b),
            _ => {}
        }
        Flow::Continue
    }

    /// Nothing to do here, but the game only ticks players for mods that listen, and the race
    /// hook (`mixins/race.rs`) is on that tick.
    fn player_tick_post(&self, _: HostSide<'_>, _: &mut mod_api::PlayerTickPostEvent) {}

    /// No heart is ever on the ground: it stays with its player.
    fn entity_join_level(&self, host: &mut dyn ServerHost, event: &mut mod_api::EntityJoinLevelEvent<'_>) -> Flow {
        if event.kind == "minecraft:item" && hearts::strays(host, host.entity(event.entity)) {
            return Flow::Cancel;
        }
        Flow::Continue
    }

    /// A PE Apple is refused to whoever lacks 3 VEXP.
    fn living_entity_use_item_start(&self, host: mod_api::HostSide, event: &mut mod_api::LivingEntityUseItemStartEvent<'_>) -> Flow {
        let mod_api::HostSide::Server(host) = host else { return Flow::Continue };
        if event.entity.is_some() || event.stack.item().id(host) != pe_apple::PE_APPLE {
            return Flow::Continue;
        }
        let Some(player) = host.players().acting_player() else { return Flow::Continue };
        if pe_apple::may_eat(host, player.uuid()) { Flow::Continue } else { Flow::Cancel }
    }

    /// A PE Apple eaten: its VEXP becomes PE for the heart.
    fn living_entity_use_item_finish(&self, host: mod_api::HostSide, event: &mut mod_api::LivingEntityUseItemFinishEvent<'_>) {
        let mod_api::HostSide::Server(host) = host else { return };
        if event.entity.is_some() || event.stack.item().id(host) != pe_apple::PE_APPLE {
            return;
        }
        if let Some(player) = host.players().acting_player() {
            pe_apple::eaten(host, player.uuid());
        }
    }

    /// PE Apples, now and then, in structure chests.
    fn loot_table_load(&self, _: &dyn mod_api::DataLoadContext, event: &mut mod_api::LootTableLoadEvent<'_>) {
        pe_apple::add_loot(event.id, event.table);
    }

    /// The recipes, handed to the server's data load: a native package's own `data/` recipes
    /// were not loaded, so JEI and the crafting table never saw them.
    fn data_pack_files(&self, _: &mut dyn ServerHost, event: &mut mod_api::DataPackFilesEvent<'_>) {
        for (path, json) in recipes::FILES {
            event.files.push(((*path).to_owned(), json.as_bytes().to_vec()));
        }
        // The blocks a pickaxe mines, given here too, as the recipes are.
        let mineable = include_bytes!("../data/minecraft/tags/block/mineable/pickaxe.json");
        event.files.push(("tags/minecraft:block/mineable/pickaxe".to_owned(), mineable.to_vec()));
    }

    /// The server's recipes of `recipes::SYNCED_TYPES` sent to each joining player, so the
    /// client's JEI and recipe book list this mod's (the client's own table has no native
    /// package's recipes) beside every other mod's.
    fn datapack_sync(&self, _: &mut dyn ServerHost, event: &mut mod_api::DatapackSyncEvent<'_>) {
        for kind in recipes::SYNCED_TYPES {
            if !event.recipe_types.iter().any(|t| t == kind) {
                event.recipe_types.push((*kind).to_owned());
            }
        }
    }

    fn recipe_sources(&self, host: &mut dyn ServerHost, event: &mut mod_api::RecipeSourcesEvent<'_>) {
        terminal::recipe_sources(host, event);
    }

    /// A craft from a Kappa Terminal's grid costs it power.
    fn item_crafted(&self, host: &mut dyn ServerHost, event: &mut mod_api::ItemCraftedEvent<'_>) {
        terminal::crafted(host, event.player);
        drive::crafted(host, event);
    }

    fn screen_render_post(&self, host: &dyn ClientHost, event: &mut mod_api::ScreenRenderPostEvent<'_>) {
        if face_screen::ours(host, event.screen) {
            face_screen::draw(host, event.draw, event.screen.rect, event.screen.mouse);
        } else if shrine_screen::ours(host, event.screen) {
            shrine_screen::draw(host, event.draw, event.screen.rect, event.screen.mouse);
        } else if altar_screen::ours(host, event.screen) {
            altar_screen::draw(host, event.draw, event.screen.rect, event.screen.mouse);
        } else if terminal::ours(event.screen) {
            terminal::draw_tip(event.draw);
        } else if guide_book::ours(host, event.screen) {
            guide_book::draw(host, event.draw, event.screen.rect, event.screen.mouse);
        }
    }

    fn screen_mouse_button_pressed_pre(&self, host: &dyn ClientHost, event: &mut mod_api::ScreenMouseButtonPressedPreEvent<'_>) -> Flow {
        if face_screen::ours(host, event.screen) {
            face_screen::pressed(event.screen.rect, event.screen.mouse, event.button);
            return Flow::Cancel;
        }
        if shrine_screen::ours(host, event.screen) {
            shrine_screen::pressed(event.screen.rect, event.screen.mouse, event.button);
            return Flow::Cancel;
        }
        if altar_screen::ours(host, event.screen) {
            altar_screen::pressed(event.screen.rect, event.screen.mouse, event.button);
            return Flow::Cancel;
        }
        if guide_book::ours(host, event.screen) {
            guide_book::pressed(event.screen.rect, event.screen.mouse, event.button);
            return Flow::Cancel;
        }
        let shift = event.modifiers & 1 != 0;
        if terminal::tabbed(event.screen) && terminal::tab_pressed(event.screen.rect, event.screen.mouse) {
            return Flow::Cancel;
        }
        if terminal::ours(event.screen) && terminal::pressed(host, event.screen.rect, event.screen.mouse, event.button, shift) {
            return Flow::Cancel;
        }
        Flow::Continue
    }

    fn screen_render_background(&self, host: &dyn ClientHost, event: &mut mod_api::ScreenRenderBackgroundEvent<'_>) {
        if terminal::ours(event.screen) {
            terminal::draw(host, event.draw, event.screen.rect, event.screen.mouse);
        }
        if terminal::tabbed(event.screen) {
            terminal::draw_tabs(host, event.draw, event.screen.rect, event.screen.mouse);
        }
    }

    fn screen_mouse_scrolled_pre(&self, host: &dyn ClientHost, event: &mut mod_api::ScreenMouseScrolledPreEvent<'_>) -> Flow {
        if face_screen::ours(host, event.screen) {
            face_screen::scrolled(event.scroll[1]);
            return Flow::Cancel;
        }
        if shrine_screen::ours(host, event.screen) {
            shrine_screen::scrolled(event.scroll[1]);
            return Flow::Cancel;
        }
        if altar_screen::ours(host, event.screen) {
            altar_screen::scrolled(event.scroll[1]);
            return Flow::Cancel;
        }
        if guide_book::ours(host, event.screen) {
            guide_book::scrolled(event.scroll[1]);
            return Flow::Cancel;
        }
        if terminal::ours(event.screen) && terminal::scrolled(event.screen.rect, event.screen.mouse, event.scroll[1]) {
            return Flow::Cancel;
        }
        Flow::Continue
    }

    fn screen_char_typed_pre(&self, _: &dyn ClientHost, event: &mut mod_api::ScreenCharTypedPreEvent<'_>) -> Flow {
        if terminal::ours(event.screen) && terminal::typed(event.c) { Flow::Cancel } else { Flow::Continue }
    }

    fn screen_key_pressed_pre(&self, host: &dyn ClientHost, event: &mut mod_api::ScreenKeyPressedPreEvent<'_>) -> Flow {
        if guide_book::ours(host, event.screen) && guide_book::key(event.key) {
            return Flow::Cancel;
        }
        if terminal::ours(event.screen) && terminal::key(event.key) { Flow::Cancel } else { Flow::Continue }
    }

    /// The Metallurgic Infuser's recipes handed to JEI, when it is installed (`jei`).
    fn client_setup(&self, host: &mut dyn ClientHost, _: &mut mod_api::ClientSetupEvent) {
        jei::publish(host);
    }

    fn client_resources_reloaded(&self, host: &mut dyn ClientHost, _: &mut mod_api::ClientResourcesReloadedEvent) {
        jei::publish(host);
    }

    fn client_tick_post(&self, host: &mut dyn ClientHost, _: &mut mod_api::ClientTickPostEvent) {
        terminal::client_tick(host);
        shrine::client_tick(host);
        gadget::client_tick(host);
        guide_book::client_tick(host);
        altar_screen::client_tick(host);
        shrine_screen::client_tick(host);
        face_screen::client_tick(host);
    }

    /// The Building Gadget's ghost of what it will build.
    fn submit_custom_geometry(&self, host: &dyn ClientHost, event: &mut mod_api::SubmitCustomGeometryEvent<'_>) {
        gadget::draw(host, &mut *event.draw);
    }

    /// The faith menu's clicks.
    fn menu_clicked(&self, host: &mut dyn ServerHost, event: &mut mod_api::MenuClickedEvent) {
        shrine::menu_clicked(host, event);
        gadget::menu_clicked(host, event);
    }

    fn menu_closed(&self, _: &mut dyn ServerHost, event: &mut mod_api::MenuClosedEvent) {
        shrine::menu_closed(event);
        gadget::menu_closed(event);
        server::menu_closed(event);
    }

    /// Virtual Experience's levels after the experience level over the hotbar.
    fn gui_render_post(&self, host: &dyn ClientHost, event: &mut mod_api::GuiRenderPostEvent<'_>) {
        if !event.gui_hidden {
            energies::draw_hud(host, event.batch);
        }
    }

    fn register_commands(&self, _: &mut dyn ServerHost, event: &mut mod_api::RegisterCommandsEvent<'_>) {
        event.commands.push(mod_api::Command::op("kappa vexp <player:player> <levels:integer>", 2));
        event.commands.push(mod_api::Command::op("kappa pe <player:player> <amount:integer>", 2));
    }

    /// `/kappa vexp`: VEXP levels given to a player. `/kappa pe`: PE for their heart.
    fn run_mod_command(&self, host: &mut dyn ServerHost, event: &mut mod_api::RunModCommandEvent<'_>) -> Flow {
        let c = event.command;
        if c.literals.first().map(|l| l.trim_start_matches('/')) != Some("kappa") {
            return Flow::Continue;
        }
        let what = c.literals.get(1).cloned().unwrap_or_default();
        if what != "vexp" && what != "pe" {
            return Flow::Continue;
        }
        let mut player = None;
        let mut levels = None;
        for a in &c.arguments {
            match &a.value {
                mod_api::CommandArgumentValue::Player(p) => player = Some(*p),
                mod_api::CommandArgumentValue::Integer(n) => levels = Some(*n),
                _ => {}
            }
        }
        let (Some(p), Some(levels)) = (player, levels) else { return Flow::Continue };
        let uuid = p.uuid();
        if what == "pe" {
            let name = p.name(host).unwrap_or_default();
            let line = if pe_apple::gift(host, uuid, levels) {
                format!("{} PE goes into {name}'s heart", levels.max(0))
            } else {
                format!("{name}'s heart can't take it now")
            };
            let _ = p.tell(host, mod_api::Text::literal(&line));
            return Flow::Cancel;
        }
        let name = p.name(host).unwrap_or_default();
        let line = if !vexp::give(host, uuid, levels.max(0) as u32) {
            format!("{name} can't be given VEXP now")
        } else if let Some(kept) = vexp::kept(host, uuid) {
            format!("{name} will have {} VEXP out of creative (in creative it never runs out)", kept / vexp::LEVEL)
        } else {
            format!("{name} has {} VEXP", vexp::of(host, uuid) / vexp::LEVEL)
        };
        let _ = p.tell(host, mod_api::Text::literal(&line));
        Flow::Cancel
    }

    /// The energies' pools written before the server goes.
    fn server_stopping(&self, _: &mut dyn ServerHost, _: &mut mod_api::ServerStoppingEvent) {
        energies::save(true);
        shrine_net::world_closed();
    }

    fn server_tick(&self, host: &mut dyn ServerHost, event: &mut ServerTickEvent<'_>) {
        if !matches!(event.phase, ServerTickPhase::ServerTickEnd { world_running: true }) {
            return;
        }
        let tick = TICKS.fetch_add(1, Ordering::Relaxed);
        drops::learn(host);
        pipes::arms_tick(host);
        pipes::energy_tick(host);
        gadget::tick(host);
        wrench::tick(host);
        shrine_net::tick(host);
        server::tick(host, tick);
        terminal::tick(host, tick);
        drive::tick(host);
        pipes::item_tick(host, tick);
        faces::tick(host, tick);
        faces::act_tick(host, tick);
        if tick % 10 == 0 {
            guide::tick(host);
            pe_apple::deliver_tolls(host);
            pe_apple::feed_dolls(host);
        }
        if tick % 5 == 0 {
            shrine::send_tick(host);
        }
        shrine::act_tick(host);
        shrine::placed_tick(host);
        if tick % 20 == 0 {
            pipes::sweep(host);
            energies::tick(host);
            vexp::creative_tick(host);
            hearts::tick(host);
            shrine::tick(host);
            second(host);
        }
    }
}

#[cfg(test)]
mod tests {
    /// The game refuses to start when a part is attached to one block twice.
    #[test]
    fn the_game_accepts_every_registration() {
        let schema = mod_api::__private::RuleSchema { category: &|_| true, position: &|_| None, rule_count: 0 };
        let mods = [mod_api::ModEntry::new("kappa_tech", super::hooks())];
        let refused = mod_api::__private::install_parts(&mods, &schema, |_| true).err();
        assert!(refused.is_none(), "{}", refused.unwrap_or_default().join("\n"));
    }

    /// Each recipe's own type is one the clients are sent, and none is the made-up
    /// `minecraft:crafting` that emptied JEI in 0.4.0.
    #[test]
    fn every_recipe_type_is_synced() {
        assert!(!crate::recipes::SYNCED_TYPES.contains(&"minecraft:crafting"));
        for (path, json) in crate::recipes::FILES {
            // Each "type" value, compact or spaced; a load condition's is not the recipe's.
            let kinds: Vec<&str> = json
                .split("\"type\"")
                .skip(1)
                .filter_map(|rest| rest.trim_start().strip_prefix(':')?.trim_start().strip_prefix('"')?.split('"').next())
                .filter(|k| !k.starts_with("neoforge:"))
                .collect();
            let kind = *kinds.first().expect(path);
            assert!(crate::recipes::SYNCED_TYPES.contains(&kind), "{path}: {kind}");
        }
    }

    use super::*;

    #[test]
    fn every_item_and_machine_has_a_tooltip() {
        for item in TOOLTIP_ITEMS {
            assert!(tooltip_for(item).is_some(), "{item}");
        }
    }
}
