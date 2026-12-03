// SPDX-License-Identifier: MIT
use crate::height_excluded::HEIGHT_EXCLUDED;
use serde_json::Value;
use std::{collections::BTreeMap, fs, path::Path};

const DEFAULT_MAX_HEIGHT: i32 = 128;
const CONFIG_FILE: &str = "mvs-placement.json";
const DUPLICATE_WELLS: [&str; 2] = ["mvs:rare_well", "mvs:small_tower_well"];

pub fn rewrite(
    config_root: Option<&Path>,
    bundle: &str,
    definitions: &mut BTreeMap<String, String>,
) {
    match bundle {
        "structures" if definitions.contains_key("mvs:bench") => {
            let max_height = config_root
                .and_then(|root| fs::read_to_string(root.join(CONFIG_FILE)).ok())
                .as_deref()
                .and_then(configured_max_height)
                .unwrap_or(DEFAULT_MAX_HEIGHT);
            cap_height(definitions, max_height);
        }
        "structure_sets" => deduplicate_wells(definitions),
        _ => {}
    }
}

fn configured_max_height(config: &str) -> Option<i32> {
    let value: Value = serde_json::from_str(config).ok()?;
    i32::try_from(value.get("max_height")?.as_i64()?).ok()
}

fn cap_height(definitions: &mut BTreeMap<String, String>, max_height: i32) {
    for &name in HEIGHT_EXCLUDED {
        let Some(json) = definitions.get_mut(name) else {
            continue;
        };
        let Ok(mut definition) = serde_json::from_str::<Value>(json) else {
            continue;
        };
        if definition["type"] != "minecraft:jigsaw"
            || !definition["project_start_to_heightmap"].is_string()
        {
            continue;
        }
        let Some(limits) = definition["horizon:piece_limited"].as_object_mut() else {
            continue;
        };
        let max_height = limits
            .get("max_y")
            .and_then(Value::as_i64)
            .map_or(i64::from(max_height), |existing| {
                existing.min(i64::from(max_height))
            });
        limits.insert("max_y".into(), Value::from(max_height));
        *json = definition.to_string();
    }
}

fn deduplicate_wells(definitions: &mut BTreeMap<String, String>) {
    let duplicate = DUPLICATE_WELLS.map(|name| {
        definitions
            .get(name)
            .and_then(|json| serde_json::from_str::<Value>(json).ok())
            .is_some_and(|set| {
                set["structures"]
                    .as_array()
                    .is_some_and(|entries| entries.iter().any(|entry| entry["structure"] == name))
            })
    });
    let Some(json) = definitions.get_mut("mvs:other_wells") else {
        return;
    };
    let Ok(mut set) = serde_json::from_str::<Value>(json) else {
        return;
    };
    let Some(entries) = set["structures"].as_array_mut() else {
        return;
    };
    let before = entries.len();
    entries.retain(|entry| {
        !DUPLICATE_WELLS
            .iter()
            .zip(duplicate)
            .any(|(name, exists)| exists && entry["structure"] == *name)
    });
    if entries.len() != before {
        *json = set.to_string();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn caps_only_listed_projected_moog_structures_and_keeps_stricter_caps() {
        let definition = json!({
            "type": "minecraft:jigsaw",
            "project_start_to_heightmap": "WORLD_SURFACE_WG",
            "start_pool": "mvs:other_decoration/bench",
            "biomes": "#c:is_overworld",
            "horizon:piece_limited": {"library": "moogs", "no_liquid": true},
        });
        let mut capped = definition.clone();
        capped["horizon:piece_limited"]["max_y"] = json!(112);
        let mut definitions = BTreeMap::from([
            ("mvs:bench".into(), definition.to_string()),
            ("mvs:cart".into(), capped.to_string()),
            ("mvs:cathedral".into(), definition.to_string()),
        ]);
        rewrite(None, "structures", &mut definitions);
        let mut expected = definition.clone();
        expected["horizon:piece_limited"]["max_y"] = json!(128);
        assert_eq!(definitions["mvs:bench"], expected.to_string());
        assert_eq!(definitions["mvs:cart"], capped.to_string());
        assert_eq!(definitions["mvs:cathedral"], definition.to_string());
        cap_height(&mut definitions, 96);
        expected["horizon:piece_limited"]["max_y"] = json!(96);
        assert_eq!(definitions["mvs:bench"], expected.to_string());
    }

    #[test]
    fn reads_the_height_as_a_signed_integer() {
        assert_eq!(configured_max_height(r#"{"max_height":-10}"#), Some(-10));
        assert_eq!(configured_max_height(r#"{"max_height":128.5}"#), None);
        assert_eq!(configured_max_height(r#"{"max_height":4294967296}"#), None);
        assert_eq!(configured_max_height("{}"), None);
    }

    #[test]
    fn removes_only_wells_with_a_dedicated_set() {
        let dedicated = json!({"structures":[{"structure":"mvs:rare_well","weight":1}]});
        let shared = json!({
            "structures": [
                {"structure":"mvs:rare_well","weight":2},
                {"structure":"mvs:small_tower_well","weight":3},
                {"structure":"mvs:acacia_well","weight":5},
            ],
            "placement": {"spacing":40,"separation":30,"salt":336692254}
        });
        let mut sets = BTreeMap::from([
            ("mvs:other_wells".into(), shared.to_string()),
            ("mvs:rare_well".into(), dedicated.to_string()),
        ]);
        rewrite(None, "structure_sets", &mut sets);
        let mut expected = shared;
        expected["structures"].as_array_mut().unwrap().remove(0);
        assert_eq!(sets["mvs:other_wells"], expected.to_string());
        assert_eq!(sets["mvs:rare_well"], dedicated.to_string());
    }
}
