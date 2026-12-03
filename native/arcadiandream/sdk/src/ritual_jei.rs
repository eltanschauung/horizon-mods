// SPDX-License-Identifier: EUPL-1.2-or-later
// Layout and artwork from Maxmani and contributors' Arcadian Dream JEI category.
use mod_api::ClientHost;
#[cfg(any(feature = "justenoughitems", test))]
use mod_api::serde_json::{Value, json};

#[cfg(feature = "justenoughitems")]
const SHRINE: &str = "arcadiandream:ritual_shrine";
#[cfg(feature = "justenoughitems")]
const TYPE: &str = "arcadiandream:ritual_crafting";
#[cfg(any(feature = "justenoughitems", test))]
const PEDESTALS: [[u16; 2]; 16] = [
    [84, 30], [120, 48], [138, 84], [120, 120], [84, 138], [48, 120], [30, 84], [48, 48],
    [57, 12], [111, 12], [156, 57], [156, 111], [111, 156], [57, 156], [12, 111], [12, 57],
];

pub fn publish(_host: &dyn ClientHost) {
    mod_api::if_installed!(_host, justenoughitems, {
        let translate = |key: &str| _host.translate(key);
        let recipes: Vec<_> = crate::machines::ritual_recipes()
            .as_object()
            .into_iter()
            .flatten()
            .map(|(name, recipe)| recipe_spec(&translate, name, recipe))
            .collect();
        justenoughitems::recipe_categories("arcadiandream", &json!({
            "categories": [{
                "id": TYPE,
                "title": translate("arcadiandream.category.ritual_crafting")
                    .unwrap_or_else(|| "Ritual Crafting".into()),
                "icon": SHRINE,
                "catalysts": [SHRINE],
                "layout": {
                    "sprite": "arcadiandream:gui/ritual_crafting",
                    "size": [184, 184],
                    "inputs": PEDESTALS,
                    "outputs": [[84, 84]]
                },
                "recipes": recipes
            }]
        }));
    });
}

#[cfg(any(feature = "justenoughitems", test))]
fn recipe_spec(translate: &impl Fn(&str) -> Option<String>, name: &str, recipe: &Value) -> Value {
    let result = &recipe["result"];
    let mut decorations = Vec::new();
    if let Some(phase) = recipe["moon_phase"].as_u64() {
        let key = format!("arcadiandream.ritual_crafting.moon_phase_{phase}");
        let label = translate(&key).unwrap_or_else(|| format!("Moon phase {phase}"));
        decorations.push(requirement(translate, "moon", 164, &label));
    }
    if let Some(dimension) = recipe["dimension"].as_str().filter(|name| !name.is_empty() && *name != "all") {
        let key = match dimension.strip_prefix("minecraft:").unwrap_or(dimension) {
            "overworld" => "arcadiandream.ritual_crafting.dimension_overworld",
            "the_nether" => "arcadiandream.ritual_crafting.dimension_nether",
            "the_end" => "arcadiandream.ritual_crafting.dimension_end",
            _ => dimension,
        };
        let label = translate(key).unwrap_or_else(|| dimension.to_owned());
        let x = if decorations.is_empty() { 164 } else { 144 };
        decorations.push(requirement(translate, "dimension", x, &label));
    }

    json!({
        "id": format!("arcadiandream:ritual_crafting/{name}"),
        "inputs": recipe["ingredients"],
        "outputs": [{
            "item": result.get("id").or_else(|| result.get("item")),
            "count": result["count"].as_u64().unwrap_or(1)
        }],
        "notes": decorations.iter().map(|icon| &icon["tooltip"]).collect::<Vec<_>>(),
        "decorations": decorations
    })
}

#[cfg(any(feature = "justenoughitems", test))]
fn requirement(translate: &impl Fn(&str) -> Option<String>, icon: &str, x: u16, label: &str) -> Value {
    let tooltip = translate("arcadiandream.ritual_crafting.requirement")
        .unwrap_or_else(|| "Requirement: %s".into()).replacen("%s", label, 1);
    json!({
        "sprite": format!("arcadiandream:gui/{icon}"),
        "position": [x, 4],
        "size": [16, 16],
        "tooltip": tooltip
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_ritual_has_visible_inputs_and_output() {
        let recipes = crate::machines::ritual_recipes().as_object().unwrap();
        assert_eq!(recipes.len(), 13);
        let mut requirements = [0, 0];
        for (name, data) in recipes {
            let display = recipe_spec(&|_| None, name, data);
            assert!(display["outputs"][0]["item"].is_string(), "{name}");
            let inputs = display["inputs"].as_array().unwrap();
            assert!((1..=PEDESTALS.len()).contains(&inputs.len()), "{name}");
            assert!(inputs.iter().all(Value::is_string), "{name}");
            for icon in display["decorations"].as_array().unwrap() {
                let sprite = icon["sprite"].as_str().unwrap();
                requirements[usize::from(sprite.ends_with("/moon"))] += 1;
                assert!(icon["tooltip"].as_str().unwrap().starts_with("Requirement: "));
            }
        }
        assert_eq!(requirements, [2, 1]);
    }
}
