//! The placing tweaks, after Effortless Building (by Requios):
//!
//! - **Turn while placing** (unbound by default): the next blocks you place face north, east, south, west, up or
//!   down (or as the game places them, the first step), shown beside the crosshair. A block with a
//!   `facing` takes the direction, a log or pillar (`axis`) the line along it. Up and down also
//!   put slabs, stairs and trapdoors in the top or bottom half.
//! - **Flip while placing** (unbound by default): slabs, stairs and trapdoors go in the top half,
//!   the bottom half, or as the game places them; with a direction too, for upside-down stairs
//!   facing the way chosen.
//! - **Build beneath** (Y): using a block while looking at nothing puts it under your feet, or
//!   when that is taken, in front of the block you stand on: bridging out, or pillaring up as you
//!   jump. Shown beside the crosshair.
//! - **Scaffolds build sideways**: using one of Block Variety's scaffolds on a scaffold puts it at
//!   the end of the row, the way you look (on its top, at the top of the column), as vanilla
//!   scaffolding does. Sneak to place it against the face you clicked instead. Without Block
//!   Variety this does nothing.
use std::collections::HashMap;
use std::sync::{LazyLock, Mutex};

use mod_api::*;

use crate::MOD_ID;

/// The client tells the server its choices: `[rotation, bridging, flip]`.
pub const CHANNEL: &str = "build_tweaks:placing";
pub const ROTATE_KEY: &str = "rotate";
pub const FLIP_KEY: &str = "flip";
pub const BRIDGE_KEY: &str = "bridge";

/// The scaffolds a row is followed through (Block Variety's, and vanilla's); vanilla's own item
/// already builds sideways, so only Block Variety's are placed so.
pub const SCAFFOLDS: &[&str] = &[
    "minecraft:scaffolding",
    "block_variety:chisel_technical_scaffoldtransparent",
    "block_variety:chisel_technical_scaffold",
    "block_variety:chisel_technical_new_scaffoldlarge",
    "block_variety:chisel_metals_aluminum_scaffold",
    "block_variety:chisel_metals_bronze_scaffold",
    "block_variety:chisel_metals_cobalt_scaffold",
    "block_variety:chisel_metals_copper_scaffold",
    "block_variety:chisel_metals_electrum_scaffold",
    "block_variety:chisel_metals_gold_scaffold",
    "block_variety:chisel_metals_invar_scaffold",
    "block_variety:chisel_metals_iron_scaffold",
    "block_variety:chisel_metals_lead_scaffold",
    "block_variety:chisel_metals_nickel_scaffold",
    "block_variety:chisel_metals_platinum_scaffold",
    "block_variety:chisel_metals_silver_scaffold",
    "block_variety:chisel_metals_steel_scaffold",
    "block_variety:chisel_metals_tin_scaffold",
    "block_variety:chisel_metals_uranium_scaffold",
];
/// How far a row or column of scaffolds is followed.
const REACH: i32 = 16;

/// The rotation steps: 0 is the game's own placement.
const DIRECTIONS: [&str; 6] = ["north", "east", "south", "west", "up", "down"];
const LABELS: [&str; 7] = ["", "N", "E", "S", "W", "Up", "Down"];
/// The flip steps: 0 is the game's own placement.
const FLIPS: [&str; 3] = ["", "Top", "Bottom"];

/// What this client chose, and when it last told the server.
struct Client {
    rotation: u8,
    bridging: bool,
    flip: u8,
    since_sent: u32,
    dirty: bool,
}
static CLIENT: Mutex<Client> = Mutex::new(Client { rotation: 0, bridging: false, flip: 0, since_sent: 0, dirty: false });

/// What a player chose: rotation step, building beneath, flip step.
type Chosen = (u8, bool, u8);

/// By player: what each chose.
static CHOSEN: LazyLock<Mutex<HashMap<u128, Chosen>>> = LazyLock::new(Default::default);
/// Blocks placed this tick to turn at the end of it: dimension, position, the state placed, the
/// state to turn it to.
type Turn = (String, [i32; 3], BlockState, BlockState);
static TO_TURN: Mutex<Vec<Turn>> = Mutex::new(Vec::new());

pub fn register(r: &mut dyn Registrar) {
    r.register_key_mapping(
        KeyRegistration::new(ROTATE_KEY, "key.keyboard.unknown")
            .label("key.build_tweaks.rotate")
            .context(KeyConflictContext::InGame),
    );
    r.register_key_mapping(
        KeyRegistration::new(FLIP_KEY, "key.keyboard.unknown")
            .label("key.build_tweaks.flip")
            .context(KeyConflictContext::InGame),
    );
    r.register_key_mapping(
        KeyRegistration::new(BRIDGE_KEY, "key.keyboard.y")
            .label("key.build_tweaks.bridge")
            .context(KeyConflictContext::InGame),
    );
}

/// The keys, each client tick; the server is told on a change, and every five seconds.
pub fn client_tick(host: &mut dyn ClientHost) {
    let mut turns = 0u8;
    while host.consume_click(MOD_ID, ROTATE_KEY) {
        turns += 1;
    }
    let mut flips = 0u8;
    while host.consume_click(MOD_ID, BRIDGE_KEY) {
        flips += 1;
    }
    let mut halves = 0u8;
    while host.consume_click(MOD_ID, FLIP_KEY) {
        halves += 1;
    }
    let send = {
        let Ok(mut c) = CLIENT.lock() else { return };
        if turns > 0 {
            c.rotation = (c.rotation + turns) % 7;
            c.dirty = true;
        }
        if flips % 2 == 1 {
            c.bridging = !c.bridging;
            c.dirty = true;
        }
        if halves > 0 {
            c.flip = (c.flip + halves) % 3;
            c.dirty = true;
        }
        c.since_sent += 1;
        if c.dirty || c.since_sent >= 100 {
            c.dirty = false;
            c.since_sent = 0;
            Some(vec![c.rotation, u8::from(c.bridging), c.flip])
        } else {
            None
        }
    };
    if let Some(data) = send {
        let _ = host.send_payload_to_server(&PayloadId(CHANNEL.into()), PayloadBytes(data));
    }
}

/// Beside the crosshair: the direction blocks will face, and whether building beneath is on.
pub fn draw(event: &mut RenderGuiPostEvent<'_>) {
    let (rotation, bridging, flip) = match CLIENT.lock() {
        Ok(c) => (c.rotation, c.bridging, c.flip),
        Err(_) => return,
    };
    if rotation == 0 && !bridging && flip == 0 {
        return;
    }
    let [w, h] = event.draw.size();
    let (x, y) = ((w / 2.0).floor() + 7.0, (h / 2.0).floor());
    let label = label(rotation, flip);
    if !label.is_empty() {
        event.draw.text(&label, [x, y - 9.0], 0xFFFF_FFFF, true);
    }
    if bridging {
        event.draw.text("Beneath", [x, y + 2.0], 0xFFFF_FF55, true);
    }
}

/// What the crosshair says of the turn and flip chosen: "E", "Top", "E Top".
fn label(rotation: u8, flip: u8) -> String {
    let parts = [LABELS.get(usize::from(rotation)), FLIPS.get(usize::from(flip))];
    parts.into_iter().flatten().filter(|s| !s.is_empty()).copied().collect::<Vec<_>>().join(" ")
}

pub struct Choice;
impl IPayloadHandler for Choice {
    fn handle(&self, bytes: PayloadBytes, ctx: &mut dyn IPayloadContext) -> Result<(), PayloadHandleError> {
        // An older client sends no flip.
        let (rotation, bridging, flip) = match bytes.0[..] {
            [r, b] => (r, b, 0),
            [r, b, f] => (r, b, f),
            _ => return Ok(()),
        };
        if rotation < 7
            && flip < 3
            && let Ok(player) = ctx.player()
            && let Ok(mut chosen) = CHOSEN.lock()
        {
            chosen.insert(player.uuid(), (rotation, bridging == 1, flip));
        }
        Ok(())
    }
}

fn chosen(player: PlayerRef) -> Chosen {
    CHOSEN.lock().ok().and_then(|c| c.get(&player.uuid()).copied()).unwrap_or((0, false, 0))
}

/// A state's text (`minecraft:oak_log[axis=y]`) turned to rotation step `rotation` and flip step
/// `flip`: its `facing` set to the direction, its `axis` to the line along it, and the half of a
/// slab, stair or trapdoor (`type`/`half` top or bottom) to the flip, or with none, up for the top
/// and down for the bottom (keeping the facing it is placed with: those can't face up). None when
/// nothing changes, or it is one half of a door, a tall plant or a bed (turning one half would
/// break it).
fn turned(state: &str, rotation: u8, flip: u8) -> Option<String> {
    let dir = usize::from(rotation).checked_sub(1).and_then(|i| DIRECTIONS.get(i)).copied();
    let (block, props) = state.split_once('[')?;
    let props = props.strip_suffix(']')?;
    let pairs = props.split(',').map(|p| p.split_once('=')).collect::<Option<Vec<_>>>()?;
    if pairs.iter().any(|&(k, v)| k == "part" || (k == "half" && (v == "upper" || v == "lower"))) {
        return None;
    }
    let is_half = |k: &str, v: &str| (k == "half" || k == "type") && (v == "top" || v == "bottom");
    let halved = pairs.iter().any(|&(k, v)| is_half(k, v));
    let vertical = matches!(dir, Some("up" | "down"));
    let half = match (flip, dir) {
        (1, _) => Some("top"),
        (2, _) => Some("bottom"),
        (_, Some("up")) if halved => Some("top"),
        (_, Some("down")) if halved => Some("bottom"),
        _ => None,
    };
    let mut changed = false;
    let mut out = Vec::new();
    for (k, v) in pairs {
        let v = match (k, dir, half) {
            ("facing", Some(d), _) if !(vertical && halved) => {
                changed = true;
                d
            }
            ("axis", Some(d), _) => {
                changed = true;
                match d {
                    "north" | "south" => "z",
                    "east" | "west" => "x",
                    _ => "y",
                }
            }
            (_, _, Some(h)) if is_half(k, v) => {
                changed = true;
                h
            }
            _ => v,
        };
        out.push(format!("{k}={v}"));
    }
    changed.then(|| format!("{block}[{}]", out.join(",")))
}

/// The state `state` turned to `rotation`, if it turns and the block has that state.
fn turned_state(host: &dyn Host, state: BlockState, rotation: u8, flip: u8) -> Option<BlockState> {
    let text = host.block_state_string(state)?;
    host.block_state_id(&turned(&text, rotation, flip)?)
}

/// A block a player placed: turned at the end of the tick to the direction they chose.
pub fn placed(host: &mut dyn ServerHost, event: &EntityPlaceEvent) {
    let Some(placer) = event.placer else { return };
    let Some(player) = host.players().server_players().into_iter().find(|p| p.entity().id() == placer.id()) else {
        return;
    };
    let (rotation, _, flip) = chosen(player);
    if rotation == 0 && flip == 0 {
        return;
    }
    let Some(to) = turned_state(host, event.state, rotation, flip) else { return };
    let Some(level) = player.level(host) else { return };
    if let Ok(mut q) = TO_TURN.lock() {
        q.push((level.dimension_id().to_owned(), [event.pos.x, event.pos.y, event.pos.z], event.state, to));
    }
}

/// Turns this level's blocks placed this tick, those still as they were placed.
pub fn level_tick(host: &mut dyn ServerHost, level: LevelRef) {
    let mine: Vec<_> = {
        let Ok(mut q) = TO_TURN.lock() else { return };
        if q.is_empty() {
            return;
        }
        let dim = level.dimension_id();
        let (mine, rest) = std::mem::take(&mut *q).into_iter().partition(|t| t.0 == dim);
        *q = rest;
        mine
    };
    for (_, pos, from, to) in mine {
        if level.block_state(host, pos) == Some(from) {
            let _ = level.set_block(host, pos, to, BlockUpdateFlags::CLIENTS | BlockUpdateFlags::NEIGHBORS);
        }
    }
}

/// The horizontal step a yaw looks along: south is +z, west -x, north -z, east +x.
fn ahead(yaw: f32) -> [i32; 2] {
    match ((yaw / 90.0).round() as i32).rem_euclid(4) {
        0 => [0, 1],
        1 => [-1, 0],
        2 => [0, -1],
        _ => [1, 0],
    }
}

fn face_of(step: [i32; 3]) -> BlockFace {
    match step {
        [0, 1, 0] => BlockFace::Up,
        [0, -1, 0] => BlockFace::Down,
        [0, 0, -1] => BlockFace::North,
        [0, 0, 1] => BlockFace::South,
        [-1, 0, 0] => BlockFace::West,
        _ => BlockFace::East,
    }
}

fn free(host: &dyn Host, level: LevelRef, pos: [i32; 3]) -> bool {
    level.block_state(host, pos).and_then(|s| host.block_states().replaceable(s)) == Some(true)
}

#[allow(clippy::too_many_arguments)]
/// Puts the block of the stack in `hand` at `pos` for the player, as a placement would: build
/// rights checked, the item used up (not in creative), the place sound played.
fn place(
    host: &mut dyn ServerHost,
    player: PlayerRef,
    level: LevelRef,
    pos: [i32; 3],
    face: BlockFace,
    hand: Hand,
    stack: &ItemStack,
    state: BlockState,
    sound: &str,
) -> bool {
    if player.may_build(host) != Some(true) || player.may_use_item_at(host, pos, face, stack) != Some(true) {
        return false;
    }
    if player.place_block(host, level, pos, state, true).is_err() {
        return false;
    }
    if player.is_creative(host) != Some(true) {
        let slot = match hand {
            Hand::Main => player.selected_slot(host).map(|s| s as u32),
            Hand::Off => Some(40),
        };
        if let Some(slot) = slot {
            let _ = player.set_inventory_slot(host, slot, stack.clone().shrink(1));
        }
    }
    level.play_sound(host, sound, pos.map(|x| f64::from(x) + 0.5), SoundSource::Blocks, 1.0, 0.8);
    true
}

/// The block an item places, in the state it is placed in: its default, turned as chosen, or for
/// a block that faces, facing as the game would face it for this look.
fn placing_state(host: &dyn Host, stack: &ItemStack, rotation: u8, flip: u8, yaw: f32) -> Option<BlockState> {
    let block = host.item_block(stack.item())?;
    let state = host.block_state_id(&block.id(host))?;
    if rotation > 0 {
        return Some(turned_state(host, state, rotation, flip).unwrap_or(state));
    }
    let text = host.block_state_string(state)?;
    let [dx, dz] = ahead(yaw);
    // Stairs face the way you look; furnaces, chests and the like face you.
    let look = if text.contains("_stairs") { [dx, dz] } else { [-dx, -dz] };
    let step = match look {
        [0, -1] => 1,
        [1, 0] => 2,
        [0, 1] => 3,
        _ => 4,
    };
    let faced = turned(&text, step, 0).filter(|t| t.contains("facing=")).and_then(|t| host.block_state_id(&t));
    let base = faced.unwrap_or(state);
    Some(turned_state(host, base, 0, flip).unwrap_or(base))
}

/// Building beneath: a block used while looking at nothing goes under the player's feet, or in
/// front of the block they stand on. Whether it was placed.
pub fn bridge(host: &mut dyn ServerHost, event: &mut RightClickItemEvent<'_>) -> bool {
    let click = &event.click;
    let Some(player) = host.player(click.player) else { return false };
    let (rotation, bridging, flip) = chosen(player);
    if !bridging || host.item_block(click.stack.item()).is_none() {
        return false;
    }
    let (Some(level), Some([x, y, z]), Some([yaw, _])) =
        (player.level(host), player.entity().position(host), player.entity().rotation(host))
    else {
        return false;
    };
    let under = [x.floor() as i32, y.floor() as i32 - 1, z.floor() as i32];
    let [dx, dz] = ahead(yaw);
    let front = [under[0] + dx, under[1], under[2] + dz];
    let (pos, face) = if free(host, level, under) {
        (under, BlockFace::Up)
    } else if free(host, level, front) {
        (front, face_of([dx, 0, dz]))
    } else {
        return false;
    };
    let Some(state) = placing_state(host, click.stack, rotation, flip, yaw) else { return false };
    let stack = click.stack.clone();
    place(host, player, level, pos, face, click.hand, &stack, state, "minecraft:block.stone.place")
}

/// A scaffold used on a scaffold (not sneaking): at the end of the row the player looks along,
/// or on its top, at the top of the column. Whether it was placed.
pub fn scaffold(host: &mut dyn ServerHost, click: &BlockClick<'_>) -> bool {
    let Some(stack) = click.stack else { return false };
    let item = stack.item().id(host);
    if !SCAFFOLDS[1..].contains(&item.as_str()) {
        return false;
    }
    let Some(player) = host.player(click.player) else { return false };
    if player.is_secondary_use_active(host).unwrap_or(false) {
        return false;
    }
    let Some(level) = player.level(host) else { return false };
    let is_scaffold = |host: &dyn Host, pos: [i32; 3]| {
        level
            .block_state(host, pos)
            .and_then(|s| host.block_state_string(s))
            .is_some_and(|s| SCAFFOLDS.contains(&s.split('[').next().unwrap_or("")))
    };
    if !is_scaffold(host, click.pos) {
        return false;
    }
    let step = if click.hit.face == [0, 1, 0] {
        [0, 1, 0]
    } else {
        let Some([yaw, _]) = player.entity().rotation(host) else { return false };
        let [dx, dz] = ahead(yaw);
        [dx, 0, dz]
    };
    let mut pos = click.pos;
    for _ in 0..REACH {
        pos = [pos[0] + step[0], pos[1] + step[1], pos[2] + step[2]];
        if is_scaffold(host, pos) {
            continue;
        }
        if !free(host, level, pos) {
            return false;
        }
        let Some(state) = host.item_block(stack.item()).and_then(|b| host.block_state_id(&b.id(host))) else {
            return false;
        };
        let stack = stack.clone();
        let sound = if item.ends_with("scaffoldtransparent") { "minecraft:block.scaffolding.place" } else { "minecraft:block.metal.place" };
        return place(host, player, level, pos, face_of(step), click.hand, &stack, state, sound);
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn facing_and_axis_turn() {
        assert_eq!(
            turned("minecraft:oak_stairs[facing=north,half=bottom,shape=straight,waterlogged=false]", 2, 0).as_deref(),
            Some("minecraft:oak_stairs[facing=east,half=bottom,shape=straight,waterlogged=false]")
        );
        assert_eq!(turned("minecraft:oak_log[axis=y]", 1, 0).as_deref(), Some("minecraft:oak_log[axis=z]"));
        assert_eq!(turned("minecraft:oak_log[axis=y]", 4, 0).as_deref(), Some("minecraft:oak_log[axis=x]"));
        assert_eq!(turned("minecraft:piston[extended=false,facing=north]", 5, 0).as_deref(), Some("minecraft:piston[extended=false,facing=up]"));
    }

    #[test]
    fn halves_and_plain_blocks_stay() {
        assert_eq!(turned("minecraft:oak_door[facing=north,half=lower,hinge=left,open=false,powered=false]", 2, 0), None);
        assert_eq!(turned("minecraft:red_bed[facing=north,occupied=false,part=foot]", 2, 0), None);
        assert_eq!(turned("minecraft:stone", 2, 0), None);
        assert_eq!(turned("minecraft:oak_log[axis=y]", 0, 0), None);
    }

    #[test]
    fn slabs_stairs_and_trapdoors_flip() {
        let slab = "minecraft:oak_slab[type=bottom,waterlogged=false]";
        assert_eq!(turned(slab, 0, 1).as_deref(), Some("minecraft:oak_slab[type=top,waterlogged=false]"));
        assert_eq!(turned(slab, 5, 0).as_deref(), Some("minecraft:oak_slab[type=top,waterlogged=false]"));
        assert_eq!(turned("minecraft:oak_slab[type=top,waterlogged=false]", 6, 0).as_deref(), Some("minecraft:oak_slab[type=bottom,waterlogged=false]"));
        // A double slab stays whole; a direction alone leaves a slab be.
        assert_eq!(turned("minecraft:oak_slab[type=double,waterlogged=false]", 0, 1), None);
        assert_eq!(turned(slab, 2, 0), None);
        let stairs = "minecraft:oak_stairs[facing=north,half=bottom,shape=straight,waterlogged=false]";
        // Up: upside down, facing as placed (stairs can't face up).
        assert_eq!(turned(stairs, 5, 0).as_deref(), Some("minecraft:oak_stairs[facing=north,half=top,shape=straight,waterlogged=false]"));
        // A direction and a flip: upside-down stairs facing east.
        assert_eq!(turned(stairs, 2, 1).as_deref(), Some("minecraft:oak_stairs[facing=east,half=top,shape=straight,waterlogged=false]"));
        let trapdoor = "minecraft:oak_trapdoor[facing=north,half=bottom,open=false,powered=false,waterlogged=false]";
        assert_eq!(turned(trapdoor, 0, 1).as_deref(), Some("minecraft:oak_trapdoor[facing=north,half=top,open=false,powered=false,waterlogged=false]"));
        // Doors keep their halves whatever is chosen; flips leave plain blocks be.
        assert_eq!(turned("minecraft:oak_door[facing=north,half=lower,hinge=left,open=false,powered=false]", 0, 1), None);
        assert_eq!(turned("minecraft:oak_log[axis=y]", 0, 2), None);
        assert_eq!(label(2, 1), "E Top");
        assert_eq!(label(0, 2), "Bottom");
        assert_eq!(label(5, 0), "Up");
    }

    #[test]
    fn yaw_looks_along() {
        assert_eq!(ahead(0.0), [0, 1]);
        assert_eq!(ahead(90.0), [-1, 0]);
        assert_eq!(ahead(-180.0), [0, -1]);
        assert_eq!(ahead(-90.0), [1, 0]);
        assert_eq!(ahead(275.0), [1, 0]);
    }
}
