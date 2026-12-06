//! Bees in chests, as Forestry put them there: a Steadfast drone in dungeon chests, and the
//! naturalist's chest of Forestry's villages (Common drones, Meadows and rain-tolerant Forest
//! princesses, a scoop, propolis and combs) in the village houses' chests, with a Monastic drone
//! for the Monastic bees Forestry's villagers sold.

use mod_api::serde_json::{Value, json};

use crate::genetics::{Bee, C_TOLERANT_FLYER, Genome, Kind, species_index};

pub const DUNGEON: &str = "minecraft:chests/simple_dungeon";
pub const VILLAGE_HOUSES: &[&str] = &[
    "minecraft:chests/village/village_plains_house",
    "minecraft:chests/village/village_desert_house",
    "minecraft:chests/village/village_savanna_house",
    "minecraft:chests/village/village_snowy_house",
    "minecraft:chests/village/village_taiga_house",
];

/// A loot entry of one bee item.
pub fn bee_entry(kind: Kind, bee: &Bee, weight: u32, count: (u32, u32)) -> Value {
    let mut functions = vec![json!({
        "function": "minecraft:set_components",
        "components": {
            "minecraft:custom_data": bee.to_snbt(),
            "minecraft:custom_model_data": {"strings": [bee.genome.species().uid]},
            "minecraft:item_name": bee.display_name(kind),
        }
    })];
    if count != (1, 1) {
        functions.push(json!({"function": "minecraft:set_count", "count": {"type": "minecraft:uniform", "min": count.0, "max": count.1}}));
    }
    json!({"type": "minecraft:item", "name": kind.item(), "weight": weight, "functions": functions})
}

fn item(id: &str, weight: u32, count: (u32, u32)) -> Value {
    let mut e = json!({"type": "minecraft:item", "name": id, "weight": weight});
    if count != (1, 1) {
        e["functions"] = json!([{"function": "minecraft:set_count", "count": {"type": "minecraft:uniform", "min": count.0, "max": count.1}}]);
    }
    e
}

fn bee(uid: &str) -> Bee {
    Bee::of_species(species_index(uid).unwrap_or(0))
}

/// The pool this mod adds to loot table `id`, if any.
pub fn pool_for(id: &str) -> Option<Value> {
    if id == DUNGEON {
        return Some(json!({
            "rolls": 1,
            "entries": [bee_entry(Kind::Drone, &bee("steadfast"), 1, (1, 1)), {"type": "minecraft:empty", "weight": 4}]
        }));
    }
    if VILLAGE_HOUSES.contains(&id) {
        let mut flyer = bee("forest");
        flyer.genome = {
            let mut g: Genome = flyer.genome;
            g.0[C_TOLERANT_FLYER] = [1, 1];
            g
        };
        return Some(json!({
            "rolls": 1,
            "entries": [
                bee_entry(Kind::Drone, &bee("common"), 8, (1, 2)),
                bee_entry(Kind::Princess, &bee("meadows"), 5, (1, 1)),
                bee_entry(Kind::Princess, &flyer, 5, (1, 1)),
                bee_entry(Kind::Drone, &bee("monastic"), 3, (1, 1)),
                item("forestry:scoop", 8, (1, 1)),
                item("forestry:propolis", 6, (2, 4)),
                item("forestry:honey_comb", 7, (4, 12)),
                item("forestry:frozen_comb", 7, (2, 10)),
                item("forestry:silky_comb", 7, (1, 6)),
                {"type": "minecraft:empty", "weight": 60}
            ]
        }));
    }
    None
}

/// Adds this mod's pool to `table` when it is one this mod fills.
pub fn add(id: &str, table: &mut Value) {
    let Some(pool) = pool_for(id) else { return };
    match table.get_mut("pools").and_then(Value::as_array_mut) {
        Some(pools) => pools.push(pool),
        None => {
            if let Some(t) = table.as_object_mut() {
                t.insert("pools".into(), json!([pool]));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dungeons_and_villages_get_bees() {
        let mut table = json!({"type": "minecraft:chest", "pools": [{"rolls": 1, "entries": []}]});
        add(DUNGEON, &mut table);
        assert_eq!(table["pools"].as_array().unwrap().len(), 2);
        let entry = &table["pools"][1]["entries"][0];
        assert_eq!(entry["name"], "forestry:bee_drone");
        assert_eq!(entry["functions"][0]["components"]["minecraft:item_name"], "Steadfast Drone");
        let mut stone = json!({"pools": []});
        add("minecraft:blocks/stone", &mut stone);
        assert_eq!(stone["pools"].as_array().unwrap().len(), 0);
        let mut house = json!({});
        add(VILLAGE_HOUSES[0], &mut house);
        assert_eq!(house["pools"][0]["entries"].as_array().unwrap().len(), 10);
    }
}
