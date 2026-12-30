//! The nautilus is a small fish and nothing more: a tenth of its size, as frail as a cod, and it
//! only swims about and flees. It can't be fed, tamed, bred, saddled, ridden or armoured, and never
//! charges. Its armour is gone from chests, and so is the recipe for the netherite one; one that
//! still wears a saddle or armour drops them.

use mod_api::serde_json::Value;
use mod_api::{EntityRef, EquipmentSlot, ServerHost};

pub const KIND: &str = "minecraft:nautilus";
const SIZE: f64 = 0.1;
const HEALTH: f64 = 3.0;
/// Its goals but for swimming about and fleeing: ramming, following food, breeding.
const GOALS: [&str; 3] = ["Charge", "tempt", "breed"];
const ARMOR: &str = "_nautilus_armor";

/// Makes `e` that fish; nothing changes on one that already is.
pub fn plain(host: &mut dyn ServerHost, e: EntityRef) {
    let Some(living) = host.living(e) else { return };
    if living.attribute_base(host, "minecraft:scale").is_none_or(|s| (s - SIZE).abs() > 1e-6) {
        living.set_attribute_base(host, "minecraft:scale", SIZE);
        living.set_attribute_base(host, "minecraft:max_health", HEALTH);
        living.set_health(host, HEALTH as f32);
    }
    if let Some(mob) = host.mob(e) {
        for goal in GOALS {
            let _ = mob.remove_goal(host, goal);
        }
    }
    for slot in [EquipmentSlot::Body, EquipmentSlot::Saddle] {
        let Some(worn) = living.equipment(host, slot) else { continue };
        let (Some(level), Some([x, y, z])) = (e.level(host), e.position(host)) else { continue };
        if matches!(living.set_equipment(host, slot, None), Ok(true)) {
            let _ = level.spawn_item(host, x, y, z, worn, 10);
        }
    }
}

/// Whether a click with `item` does nothing to it: all but naming it.
pub fn ignores(kind: &str, item: Option<&str>) -> bool {
    kind == KIND && item != Some("minecraft:name_tag")
}

pub fn files() -> Vec<(String, Vec<u8>)> {
    vec![(
        "recipe/minecraft:netherite_nautilus_armor_smithing".into(),
        br#"{"neoforge:conditions":[{"type":"neoforge:false"}]}"#.to_vec(),
    )]
}

/// Every nautilus armour in a loot table made nothing, its weight kept; how many there were.
pub fn drop_armor(table: &mut Value) -> usize {
    match table {
        Value::Object(o) => {
            if o.get("type").and_then(Value::as_str) == Some("minecraft:item")
                && o.get("name").and_then(Value::as_str).is_some_and(|n| n.ends_with(ARMOR))
            {
                o.remove("name");
                o.remove("functions");
                o.insert("type".into(), "minecraft:empty".into());
                return 1;
            }
            o.values_mut().map(drop_armor).sum()
        }
        Value::Array(a) => a.iter_mut().map(drop_armor).sum(),
        _ => 0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chests_hold_no_nautilus_armor() {
        let mut t: Value = mod_api::serde_json::from_str(
            r#"{"pools":[{"rolls":1,"entries":[{"type":"minecraft:item","name":"minecraft:iron_nautilus_armor","weight":3},{"type":"minecraft:item","name":"minecraft:nautilus_shell","weight":2}]}]}"#,
        )
        .unwrap();
        assert_eq!(drop_armor(&mut t), 1);
        let entries = &t["pools"][0]["entries"];
        assert_eq!((entries[0]["type"].as_str(), entries[0]["weight"].as_i64()), (Some("minecraft:empty"), Some(3)));
        assert!(entries[0].get("name").is_none());
        assert_eq!(entries[1]["name"], "minecraft:nautilus_shell");
    }

    #[test]
    fn only_a_name_tag_does_anything_to_it() {
        assert!(ignores(KIND, None) && ignores(KIND, Some("minecraft:pufferfish")) && ignores(KIND, Some("minecraft:saddle")));
        assert!(!ignores(KIND, Some("minecraft:name_tag")) && !ignores("minecraft:horse", None));
    }
}
