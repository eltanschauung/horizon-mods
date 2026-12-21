//! The chisel's groups in Just Enough Items (and REI or EMI for Horizon), when it is installed:
//! handed over through JEI's own call for a mod's categories. Nothing here touches the recipes the
//! server sends, so no other mod's recipes can go missing from JEI because of it.
//!
//! One category, "Chisel": for each group, its blocks in, and up to 9 of them out per recipe (JEI
//! shows no more), so a group of 40 is 5 recipes. Looking up any block's uses or recipes finds
//! every block it chisels into.
use mod_api::ClientHost;
#[cfg(any(feature = "justenoughitems", test))]
use mod_api::serde_json::{Value, json};

/// The most outputs JEI shows in one recipe.
#[cfg(any(feature = "justenoughitems", test))]
const PER_RECIPE: usize = 9;

/// Hands JEI the chisel's category (at client setup and on a resource reload).
pub fn publish(_host: &dyn ClientHost) {
    mod_api::if_installed!(_host, justenoughitems, {
        justenoughitems::recipe_categories("block_variety", &categories());
    });
}

/// Every group the chisel turns, as `group_of` finds them (the scaffolds' is `scaffolds`' own), each
/// once, with its blocks that have an item, and a block it is the group of.
#[cfg(any(feature = "justenoughitems", test))]
fn groups() -> Vec<(&'static str, Vec<&'static str>)> {
    let blocks = crate::groups::GROUPS.iter().flat_map(|g| g.iter().copied()).chain(crate::scaffolds::SCAFFOLDS.iter().copied());
    let mut found: Vec<(&'static str, Vec<&'static str>)> = Vec::new();
    let mut seen: Vec<Vec<&'static str>> = Vec::new();
    for block in blocks {
        let Some(group) = crate::group_of(block) else { continue };
        let entries = crate::entries(group);
        let mut set = entries.clone();
        set.sort_unstable();
        if entries.len() > 1 && !seen.contains(&set) {
            seen.push(set);
            // Named for its first block whose group it is: each block has one, so no two clash.
            let key = group
                .iter()
                .copied()
                .find(|b| crate::group_of(b).is_some_and(|g| std::ptr::eq(g, group)))
                .unwrap_or(block);
            found.push((key, entries));
        }
    }
    found
}

#[cfg(any(feature = "justenoughitems", test))]
fn categories() -> Value {
    let mut recipes = Vec::new();
    for (key, group) in groups() {
        let base = key.replace(':', "_");
        for (k, chunk) in group.chunks(PER_RECIPE).enumerate() {
            recipes.push(json!({
                "id": format!("block_variety:chisel/{base}/{k}"),
                "inputs": [group.clone()],
                "outputs": chunk.iter().map(|b| json!({ "item": b, "count": 1 })).collect::<Vec<_>>(),
                "notes": ["Any of these chisels into any other"],
            }));
        }
    }
    json!({
        "categories": [{
            "id": "block_variety:chisel",
            "title": "Chisel",
            "icon": crate::CHISEL,
            "catalysts": [crate::CHISEL],
            "recipes": recipes,
        }]
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_chiselable_block_is_shown_once_per_group() {
        let c = categories();
        let cat = &c["categories"][0];
        assert_eq!(cat["catalysts"][0], crate::CHISEL);
        let recipes = cat["recipes"].as_array().unwrap();
        let mut ids: Vec<&str> = recipes.iter().map(|r| r["id"].as_str().unwrap()).collect();
        let n = ids.len();
        ids.sort();
        ids.dedup();
        assert_eq!(ids.len(), n, "recipe ids are unique");
        assert!(recipes.iter().all(|r| {
            let out = r["outputs"].as_array().unwrap().len();
            (1..=PER_RECIPE).contains(&out) && r["inputs"].as_array().unwrap().len() == 1
        }));
        let shown: usize = recipes.iter().map(|r| r["outputs"].as_array().unwrap().len()).sum();
        assert_eq!(shown, groups().iter().map(|(_, g)| g.len()).sum::<usize>());
        // The factory blocks: one group, all 21.
        let (_, factory) = groups().into_iter().find(|(_, g)| g.contains(&"block_variety:chisel_factory_circuit")).unwrap();
        assert!(factory.iter().filter(|b| b.contains("chisel_factory")).count() >= 21);
        assert!(!recipes.iter().any(|r| r["outputs"].to_string().contains("wall_torch")), "itemless blocks stay out");
    }
}
