use mod_api::serde_json::Value;

pub fn fix_block_loot_conditions(table_id: &str, table: &mut Value) {
    if table_id.starts_with("block_variety:blocks/") {
        visit(table, false);
    }
}

fn visit(value: &mut Value, is_condition: bool) {
    match value {
        Value::Array(values) => {
            for value in values {
                visit(value, is_condition);
            }
        }
        Value::Object(fields) => {
            // A legacy inline condition names its type in "condition".
            // On a pool or entry, a string in that field is a named predicate.
            if is_condition
                && !fields.contains_key("type")
                && fields.get("condition").is_some_and(Value::is_string)
                && let Some(kind) = fields.remove("condition")
            {
                fields.insert("type".into(), kind);
            }
            for (name, child) in fields {
                let child_is_condition = match name.as_str() {
                    "condition" | "conditions" => true,
                    "term" | "terms" => is_condition,
                    _ => false,
                };
                visit(child, child_is_condition);
            }
        }
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mod_api::serde_json::json;

    #[test]
    fn replaces_legacy_inline_conditions_and_preserves_predicate_references() {
        let source = json!({"pools": [{
            "rolls": 1,
            "condition": "minecraft:tool/can_silk_touch",
            "conditions": [{"condition": "minecraft:survives_explosion"}],
            "entries": [{"type": "minecraft:item", "name": "block_variety:oak_table",
                "condition": {"type": "minecraft:inverted", "term": {"condition": "minecraft:survives_explosion"}}
            }]
        }]});
        let mut table = source.clone();
        fix_block_loot_conditions("block_variety:blocks/oak_table", &mut table);
        let mut expected = source.clone();
        let condition = json!({"type": "minecraft:survives_explosion"});
        expected["pools"][0]["conditions"][0] = condition.clone();
        expected["pools"][0]["entries"][0]["condition"]["term"] = condition;
        assert_eq!(table, expected);

        let mut vanilla = source.clone();
        fix_block_loot_conditions("minecraft:blocks/oak_planks", &mut vanilla);
        assert_eq!(vanilla, source);
    }
}
