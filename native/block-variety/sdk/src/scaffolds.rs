//! Every scaffold chisels into every other: vanilla scaffolding, the transparent one, the factory
//! scaffold, the large one and the fifteen metal ones. Each still chisels into the rest of its own
//! group too, so the blocks reached from it stay reachable.
use std::collections::HashMap;
use std::sync::LazyLock;

/// Every scaffold (the vanilla one first).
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

/// Each scaffold's chisel group: every scaffold, then the rest of its own group.
pub static GROUPS: LazyLock<HashMap<&'static str, &'static [&'static str]>> = LazyLock::new(|| {
    SCAFFOLDS
        .iter()
        .map(|&s| {
            let own = crate::groups::GROUPS.iter().find(|g| g.contains(&s)).copied().unwrap_or(&[]);
            let mut all: Vec<&'static str> = SCAFFOLDS.to_vec();
            all.extend(own.iter().copied().filter(|b| !SCAFFOLDS.contains(b)));
            (s, &*Box::leak(all.into_boxed_slice()))
        })
        .collect()
});

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_scaffold_chisels_into_every_other() {
        for s in SCAFFOLDS {
            let g = crate::group_of(s).expect("a scaffold is chiselled");
            assert!(SCAFFOLDS.iter().all(|o| g.contains(o)), "{s}");
        }
        let iron = crate::group_of("block_variety:chisel_metals_iron_scaffold").unwrap();
        assert!(iron.iter().any(|b| b.contains("iron") && !b.contains("scaffold")), "its own metal stays");
        assert!(crate::entries(iron).len() > SCAFFOLDS.len());
    }
}
