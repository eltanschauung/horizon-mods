//! MrCrayfish's Furniture Mod: Refurbished's furniture at work (gen.py makes the blocks, and
//! `furniture_ids` lists those that work). Right-click a chair, stool or sofa with an empty hand
//! to sit on it, and sneak to get up. A kitchen sink or basin fills a bucket or a glass bottle with
//! water. A table joins the tables beside it, as its legs show.
use mod_api::*;
use std::collections::HashMap;
use std::sync::{LazyLock, Mutex};

use crate::furniture_ids::{SEATS, SINKS, TABLES};

/// What a seat is: an invisible item display the sitter rides.
const SEAT: &str = "minecraft:item_display";
const SEAT_TAG: &str = "block_variety_seat";

/// Who sits on a seat, in which level, on which block.
type Sitter = (u128, String, [i32; 3]);

/// The seats taken, by seat entity.
static TAKEN: LazyLock<Mutex<HashMap<u32, Sitter>>> = LazyLock::new(Default::default);

/// `block_variety:oak_table[north=true]` without its properties.
pub fn block_of(state: &str) -> &str {
    state.split('[').next().unwrap_or(state)
}

/// How high a sitter sits on `block`, if it is a seat.
pub fn seat_height(block: &str) -> Option<f64> {
    SEATS.iter().find(|(id, _)| *id == block).map(|(_, h)| *h)
}

pub fn is_sink(block: &str) -> bool {
    SINKS.contains(&block)
}

pub fn is_table(block: &str) -> bool {
    TABLES.contains(&block)
}

/// Sits `player` on the seat at `pos`, unless someone sits there: whether they sat.
pub fn sit(host: &mut dyn ServerHost, player: PlayerRef, level: LevelRef, pos: [i32; 3], height: f64) -> bool {
    let dimension = level.dimension_id().to_owned();
    if TAKEN.lock().is_ok_and(|t| t.values().any(|(_, d, p)| *d == dimension && *p == pos)) {
        return false;
    }
    let nbt: Compound = [("Tags".into(), Tag::List(vec![Tag::String(SEAT_TAG.into())]))].into();
    let at = [f64::from(pos[0]) + 0.5, f64::from(pos[1]) + height, f64::from(pos[2]) + 0.5];
    let Some(id) = host.summon(&dimension, SEAT, at, nbt) else { return false };
    let Some(seat) = host.entity(id) else { return false };
    if !player.entity().start_riding(host, seat, true) {
        let _ = seat.remove(host, RemovalReason::Discarded);
        return false;
    }
    if let Ok(mut t) = TAKEN.lock() {
        t.insert(id, (player.uuid(), dimension, pos));
    }
    true
}

/// Each tick: a seat whose sitter got up, or whose block is gone, goes too.
pub fn tick(host: &mut dyn ServerHost) {
    let taken: Vec<(u32, u128, [i32; 3])> = match TAKEN.lock() {
        Ok(t) if !t.is_empty() => t.iter().map(|(s, (p, _, at))| (*s, *p, *at)).collect(),
        _ => return,
    };
    for (seat, player, pos) in taken {
        let sitter = host.player(player);
        let sitting = sitter
            .and_then(|p| p.entity().vehicle(host))
            .is_some_and(|v| v.id() == seat);
        let entity = host.entity(seat);
        let still_a_seat = entity
            .and_then(|e| e.level(host))
            .and_then(|level| level.block_state(host, pos))
            .and_then(|state| host.block_state_string(state))
            .is_some_and(|state| seat_height(block_of(&state)).is_some());
        if sitting && still_a_seat {
            continue;
        }
        if sitting && let Some(p) = sitter {
            let _ = p.entity().stop_riding(host);
        }
        if let Some(e) = entity {
            let _ = e.remove(host, RemovalReason::Discarded);
        }
        if let Ok(mut t) = TAKEN.lock() {
            t.remove(&seat);
        }
    }
}

/// What a sink fills `item` with, and the sound of it.
fn filled(item: &str) -> Option<(&'static str, &'static str)> {
    match item {
        "minecraft:bucket" => Some(("minecraft:water_bucket", "minecraft:item.bucket.fill")),
        "minecraft:glass_bottle" => Some(("minecraft:potion", "minecraft:item.bottle.fill")),
        _ => None,
    }
}

/// A sink fills the bucket or bottle in `player`'s `hand` with water: whether it did.
pub fn fill(host: &mut dyn ServerHost, player: PlayerRef, level: LevelRef, pos: [i32; 3], hand: Hand, item: &str) -> bool {
    let Some((out, sound)) = filled(item) else { return false };
    let Some(key) = crate::item_key(host, out) else { return false };
    let mut stack = ItemStack::of(key);
    if out == "minecraft:potion" {
        let water: Compound = [("potion".into(), Tag::String("minecraft:water".into()))].into();
        let patch: Compound = [("minecraft:potion_contents".into(), Tag::Compound(water))].into();
        if stack.apply_components(&patch).is_err() {
            return false;
        }
    }
    let place = ItemPlace::PlayerHand { player: player.uuid(), hand };
    let resource = ItemResource::of(&stack);
    let done = host
        .transaction(|host, tx| if place.exchange(host, tx, &resource, 1) == 1 { Ok(()) } else { Err(()) })
        .is_ok();
    if done {
        let at = [f64::from(pos[0]) + 0.5, f64::from(pos[1]) + 0.5, f64::from(pos[2]) + 0.5];
        level.play_sound(host, sound, at, SoundSource::Blocks, 1.0, 1.0);
    }
    done
}

/// `state` with `property` set to `value`, as text: `None` if it hasn't that property.
pub fn with_property(state: &str, property: &str, value: &str) -> Option<String> {
    let (block, props) = state.split_once('[')?;
    let props = props.strip_suffix(']')?;
    let mut found = false;
    let props: Vec<String> = props
        .split(',')
        .map(|kv| match kv.split_once('=') {
            Some((k, _)) if k == property => {
                found = true;
                format!("{k}={value}")
            }
            _ => kv.to_owned(),
        })
        .collect();
    found.then(|| format!("{block}[{}]", props.join(",")))
}

fn joined(level: &dyn LevelHost, neighbour: BlockState) -> bool {
    level.state_string(neighbour).is_some_and(|s| is_table(block_of(&s)))
}

fn set(level: &dyn LevelHost, state: BlockState, side: &str, value: bool) -> Option<BlockState> {
    let text = level.state_string(state)?;
    level.block_state_id(&with_property(&text, side, if value { "true" } else { "false" })?)
}

fn side_of(direction: Direction) -> Option<(&'static str, [i32; 3])> {
    match direction {
        Direction::North => Some(("north", [0, 0, -1])),
        Direction::South => Some(("south", [0, 0, 1])),
        Direction::West => Some(("west", [-1, 0, 0])),
        Direction::East => Some(("east", [1, 0, 0])),
        _ => None,
    }
}

/// A table: each side joined while a table stands there.
pub struct Table;

#[mod_api::horizon_part]
impl BlockPart for Table {
    fn update_shape(&self, level: &mut dyn LevelTicksHost, event: &mut UpdateShapeEvent) -> Option<BlockState> {
        let (side, _) = side_of(event.direction)?;
        let level: &dyn LevelHost = &*level;
        set(level, event.state, side, joined(level, event.neighbour))
    }

    fn state_for_placement(&self, level: &dyn LevelHost, event: &mut StateForPlacementEvent<'_>) -> Option<Option<BlockState>> {
        let pos = event.context.pos;
        let mut state = event.state;
        for direction in [Direction::North, Direction::South, Direction::West, Direction::East] {
            let (side, d) = side_of(direction)?;
            let next = level.block_state([pos.x + d[0], pos.y + d[1], pos.z + d[2]]).is_some_and(|n| joined(level, n));
            state = set(level, state, side, next)?;
        }
        Some(Some(state))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tables_side_is_set_and_nothing_else() {
        let t = "block_variety:oak_table[east=false,north=false,south=false,west=false]";
        assert_eq!(
            with_property(t, "north", "true").as_deref(),
            Some("block_variety:oak_table[east=false,north=true,south=false,west=false]")
        );
        assert_eq!(with_property(t, "up", "true"), None);
        assert_eq!(with_property("block_variety:oak_table", "north", "true"), None);
    }

    #[test]
    fn the_working_furniture_is_listed() {
        assert!(seat_height("block_variety:oak_chair").is_some());
        assert!(seat_height("block_variety:red_sofa").is_some());
        assert!(seat_height("block_variety:white_stool").is_some());
        assert!(is_sink("block_variety:oak_kitchen_sink") && is_sink("block_variety:white_basin"));
        assert!(is_table("block_variety:oak_table") && !is_table("block_variety:oak_chair"));
        for (seat, _) in SEATS {
            assert!(crate::group_of(seat).is_some(), "{seat} chisels");
        }
        assert_eq!(filled("minecraft:bucket").map(|f| f.0), Some("minecraft:water_bucket"));
        assert_eq!(filled("minecraft:stick"), None);
    }
}
