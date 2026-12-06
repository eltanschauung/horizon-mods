//! The hives' drops (Forestry's `BlockBeehives.getDrops` and the `HiveDrop`s of
//! `PluginApiculture`): a princess (up to ten tries over the hive's drops, shuffled), a drone,
//! and the hive's comb, each from the first of its drops whose chance rolls. A princess is ignoble
//! by its drop's ignoble share.

use crate::genetics::{Bee, C_TOLERANT_FLYER, Genome, Kind, Rng, species_index};

pub struct HiveDrop {
    pub species: &'static str,
    /// The Forest hive's rain-tolerant Forest bees.
    pub tolerant_flyer: bool,
    /// Percent.
    pub chance: u32,
    pub ignoble: f32,
}

pub struct Hive {
    pub block: &'static str,
    pub drops: &'static [HiveDrop],
    pub comb: &'static str,
}

const fn d(species: &'static str, chance: u32, ignoble: f32) -> HiveDrop {
    HiveDrop { species, tolerant_flyer: false, chance, ignoble }
}

pub const HIVES: &[Hive] = &[
    Hive {
        block: "forestry:forest_hive",
        drops: &[
            d("forest", 80, 0.7),
            HiveDrop { species: "forest", tolerant_flyer: true, chance: 8, ignoble: 0.0 },
            d("valiant", 3, 0.0),
        ],
        comb: "forestry:honey_comb",
    },
    Hive { block: "forestry:meadows_hive", drops: &[d("meadows", 80, 0.7), d("valiant", 3, 0.0)], comb: "forestry:honey_comb" },
    Hive { block: "forestry:modest_hive", drops: &[d("modest", 80, 0.7), d("valiant", 3, 0.0)], comb: "forestry:parched_comb" },
    Hive { block: "forestry:tropical_hive", drops: &[d("tropical", 80, 0.7), d("valiant", 3, 0.0)], comb: "forestry:silky_comb" },
    Hive { block: "forestry:ender_hive", drops: &[d("ended", 90, 0.0)], comb: "forestry:mysterious_comb" },
    Hive { block: "forestry:wintry_hive", drops: &[d("wintry", 80, 0.5), d("valiant", 3, 0.0)], comb: "forestry:frozen_comb" },
    Hive { block: "forestry:marshy_hive", drops: &[d("marshy", 80, 0.4), d("valiant", 3, 0.0)], comb: "forestry:mossy_comb" },
];

pub fn hive(block: &str) -> Option<&'static Hive> {
    HIVES.iter().find(|h| h.block == block)
}

fn genome(drop: &HiveDrop) -> Genome {
    let mut g = Genome::of_species(species_index(drop.species).unwrap_or(0));
    if drop.tolerant_flyer {
        g.0[C_TOLERANT_FLYER] = [1, 1];
    }
    g
}

pub enum Drop {
    Bee(Kind, Bee),
    Item(&'static str),
}

pub fn roll(hive: &Hive, rng: &mut Rng) -> Vec<Drop> {
    let mut order: Vec<&HiveDrop> = hive.drops.iter().collect();
    for i in (1..order.len()).rev() {
        order.swap(i, rng.below(i as u32 + 1) as usize);
    }
    let mut out = Vec::new();
    'princess: for _ in 0..=10 {
        for drop in &order {
            if rng.below(100) < drop.chance {
                let mut bee = Bee::new(genome(drop), true, 0);
                if rng.float() < drop.ignoble {
                    bee.pristine = false;
                }
                out.push(Drop::Bee(Kind::Princess, bee));
                break 'princess;
            }
        }
    }
    if let Some(drop) = order.iter().find(|drop| rng.below(100) < drop.chance) {
        out.push(Drop::Bee(Kind::Drone, Bee::new(genome(drop), true, 0)));
    }
    if order.iter().any(|drop| rng.below(100) < drop.chance) {
        out.push(Drop::Item(hive.comb));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_forest_hive_nearly_always_gives_a_princess_drone_and_comb() {
        let mut rng = Rng::new(11);
        let h = hive("forestry:forest_hive").unwrap();
        let (mut princesses, mut ignoble, mut valiant) = (0, 0, 0);
        let n = 2000;
        for _ in 0..n {
            let drops = roll(h, &mut rng);
            for d in &drops {
                if let Drop::Bee(Kind::Princess, b) = d {
                    princesses += 1;
                    ignoble += usize::from(!b.pristine);
                    valiant += usize::from(b.genome.species().uid == "valiant");
                }
            }
            assert!(drops.len() <= 3);
        }
        assert!(princesses > n * 99 / 100);
        // Most come from the 80 percent Forest drop, 70 percent of those ignoble.
        assert!((n * 45 / 100..n * 75 / 100).contains(&ignoble), "{ignoble}");
        assert!(valiant > 0 && valiant < n / 10);
    }

    #[test]
    fn every_hive_names_real_species() {
        for h in HIVES {
            for d in h.drops {
                assert!(species_index(d.species).is_some(), "{}", d.species);
            }
        }
    }
}
