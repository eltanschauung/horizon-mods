//! The scaffolds are a chisel group of their own: vanilla scaffolding, the transparent one, the
//! factory scaffold, the large one and the fifteen metal ones chisel into one another, and into
//! nothing else. The way in is one way: a metal's blocks still chisel into its scaffold (a gold
//! block into gold scaffolding), but no scaffold goes back. Before, 8 iron bars made 8 factory
//! scaffolds, those became gold scaffolds and those became gold blocks, 9 gold ingots each.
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

/// The scaffolds' group, when `block` is a scaffold.
pub fn group(block: &str) -> Option<&'static [&'static str]> {
    SCAFFOLDS.contains(&block).then_some(SCAFFOLDS)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scaffolds_chisel_into_scaffolds_only() {
        for s in SCAFFOLDS {
            assert_eq!(crate::group_of(s), Some(SCAFFOLDS), "{s}");
        }
        // A metal's blocks still reach its scaffold, and the scaffold only reaches scaffolds.
        let gold = crate::group_of("minecraft:gold_block").unwrap();
        assert!(gold.contains(&"block_variety:chisel_metals_gold_scaffold"));
        let back = crate::group_of("block_variety:chisel_metals_gold_scaffold").unwrap();
        assert!(!back.contains(&"minecraft:gold_block"));
        assert!(!crate::group_of("block_variety:chisel_technical_scaffold").unwrap().iter().any(|b| b.contains("gold_block") || b.contains("iron_block")));
        // The rest of a metal's group still chisels as before.
        assert!(crate::group_of("block_variety:chisel_metals_tin_machine").unwrap().contains(&"block_variety:chisel_metals_tin_bolted"));
    }
}
