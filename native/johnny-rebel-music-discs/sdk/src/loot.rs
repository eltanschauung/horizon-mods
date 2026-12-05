use mod_api::serde_json::{Value, json};

fn disc_name(entry: &Value) -> Option<&str> {
    if !matches!(entry["type"].as_str(), Some("minecraft:item" | "item")) {
        return None;
    }
    let name = entry["name"].as_str()?;
    let (namespace, path) = name.split_once(':').unwrap_or(("minecraft", name));
    (namespace != "johnny_rebel_music_discs" && path.starts_with("music_disc_")).then_some(name)
}

fn disc_count(entry: &Value) -> usize {
    if let Some(children) = entry["children"].as_array() {
        return children.iter().map(disc_count).sum();
    }
    usize::from(disc_name(entry).is_some())
}

fn add_choices(entry: &mut Value, original_count: usize) {
    if let Some(children) = entry.get_mut("children").and_then(Value::as_array_mut) {
        for child in children {
            add_choices(child, original_count);
        }
        return;
    }
    let Some(name) = disc_name(entry) else {
        return;
    };
    let mut choices = vec![json!({
        "type": "minecraft:item",
        "name": name,
        "weight": original_count,
    })];
    choices.extend(super::DISC_EVENT_IDS.iter().map(|&(_, song)| {
        let (_, track) = song.split_once(':').expect("disc song ID");
        json!({
            "type": "minecraft:item",
            "name": format!("johnny_rebel_music_discs:music_disc_{track}"),
        })
    }));
    // Keep the original weight, conditions and modifiers on the outer entry.
    // Once the pool selects a disc, each new track gets the average share of
    // an original track, while original discs keep their relative weights.
    let entry = entry.as_object_mut().expect("disc item entry");
    entry.remove("name");
    entry.insert("type".into(), json!("minecraft:loot_table"));
    entry.insert(
        "value".into(),
        json!({"pools": [{"rolls": 1, "entries": choices}]}),
    );
}

pub fn add_music_discs(table: &mut Value) {
    for pool in table
        .get_mut("pools")
        .and_then(Value::as_array_mut)
        .into_iter()
        .flatten()
    {
        let Some(entries) = pool.get_mut("entries").and_then(Value::as_array_mut) else {
            continue;
        };
        let count = entries.iter().map(disc_count).sum();
        if count > 0 {
            for entry in entries {
                add_choices(entry, count);
            }
        }
    }
}
