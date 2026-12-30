//! The Metallurgic Infuser's recipes and the Faith Energy Point in Just Enough Items (and REI or EMI for Horizon), when it is
//! installed: handed over through JEI's own call for a mod's categories, as Arcadian Dream hands
//! over its rituals. Nothing here touches the recipes the server sends, so no other mod's recipes
//! can go missing from JEI because of it.
use mod_api::ClientHost;
#[cfg(any(feature = "justenoughitems", test))]
use mod_api::serde_json::{Value, json};

#[cfg(any(feature = "justenoughitems", test))]
use crate::{infuser, shrine};

/// Hands JEI the categories (at client setup and on a resource reload).
pub fn publish(_host: &dyn ClientHost) {
    mod_api::if_installed!(_host, justenoughitems, {
        justenoughitems::recipe_categories("kappa_tech", &categories());
    });
}

/// The items that give an infuse type, and how much each gives.
#[cfg(any(feature = "justenoughitems", test))]
fn sources(infuse: infuser::Infuse) -> Vec<(&'static str, u32)> {
    ["minecraft:diamond", "minecraft:diamond_block"]
        .into_iter()
        .filter_map(|item| infuser::infuse_of(item).filter(|(i, _)| *i == infuse).map(|(_, n)| (item, n)))
        .collect()
}

#[cfg(any(feature = "justenoughitems", test))]
fn categories() -> Value {
    let recipes: Vec<Value> = infuser::RECIPES
        .iter()
        .map(|r| {
            let given: Vec<String> = sources(r.infuse).iter().map(|(item, n)| format!("{item}: {n}")).collect();
            json!({
                "id": format!("kappa_tech:metallurgic_infusing/{}", r.output.trim_start_matches("kappa_tech:")),
                "inputs": [[r.input], sources(r.infuse).iter().map(|(item, _)| *item).collect::<Vec<_>>()],
                "outputs": [{ "item": r.output, "count": 1 }],
                "notes": [
                    format!("Infuse: {} {}", r.amount, r.infuse.name()),
                    format!("{} gives ({})", r.infuse.name(), given.join(", ")),
                    format!("Energy: {} FE ({} FE/t for {} ticks)", infuser::USAGE * infuser::TICKS, infuser::USAGE, infuser::TICKS),
                ],
            })
        })
        .collect();
    json!({
        "categories": [{
            "id": "kappa_tech:metallurgic_infusing",
            "title": "Metallurgic Infuser",
            "icon": infuser::INFUSER,
            "catalysts": [infuser::INFUSER],
            "recipes": recipes,
        }, {
            "id": "kappa_tech:faith_altar",
            "title": "Faith Altar",
            "icon": shrine::FAITH_POINT,
            "catalysts": [shrine::TORII, shrine::SHRINE],
            "recipes": [{
                "id": "kappa_tech:faith_altar/faith_point",
                "inputs": [[shrine::MAX_DOLL_POINT]],
                "outputs": [{ "item": shrine::FAITH_POINT, "count": 1 }],
                "notes": [
                    format!("Faith: {} {}", crate::shrine_net::POINT_COST, shrine::UNIT),
                    "Right-click your Faith Altar or Faith Shrine with it",
                    format!("Also given for each {} {} over your pool's cap", shrine::grouped(shrine::REFUND_EACH), shrine::UNIT),
                ],
            }],
        }]
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_infuser_recipe_is_handed_to_jei() {
        let c = categories();
        let cat = &c["categories"][0];
        assert_eq!(cat["catalysts"][0], infuser::INFUSER);
        let recipes = cat["recipes"].as_array().unwrap();
        assert_eq!(recipes.len(), infuser::RECIPES.len());
        let r = &recipes[0];
        assert_eq!(r["inputs"][0][0], infuser::KAPPA_ALLOY);
        assert_eq!(r["inputs"][1], json!(["minecraft:diamond", "minecraft:diamond_block"]));
        assert_eq!(r["outputs"][0]["item"], infuser::UPGRADED_ALLOY);
        assert_eq!(r["notes"][0], "Infuse: 20 Diamond");
        let point = &c["categories"][1]["recipes"][0];
        assert_eq!(point["inputs"], json!([[shrine::MAX_DOLL_POINT]]));
        assert_eq!(point["outputs"][0]["item"], shrine::FAITH_POINT);
        assert_eq!(point["notes"][0], "Faith: 100 ☆E");
        assert_eq!(r["notes"][2], "Energy: 4000 FE (20 FE/t for 200 ticks)");
    }
}
