//! Where each housing stands, looked at from the server's tick (a block entity's tick has no
//! level to look in): its biome's temperature and humidity, day or night, rain, open sky, the
//! queen's flowers in her territory, and (for the hermits) whether any creature is there.
//!
//! A housing's tick says what its queen looks for ([`want`]); every second up to 16 housings not
//! looked at in the last five seconds are looked at again.

use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{LazyLock, Mutex};

use mod_api::{LevelRef, ServerHost};

use crate::genetics::{Env, humidity_of, temperature_of, today};
use crate::housing::{APIARY, BEE_HOUSE};
use crate::species::TERRITORY;

#[derive(Clone, Copy, Debug, PartialEq)]
struct Want {
    flowers: Option<(u8, u8)>,
    hermit: bool,
    seen: u64,
}

static WANT: LazyLock<Mutex<HashMap<[i32; 3], Want>>> = LazyLock::new(Default::default);
static ENV: LazyLock<Mutex<HashMap<[i32; 3], (Env, u64)>>> = LazyLock::new(Default::default);
static TICK: AtomicU64 = AtomicU64::new(0);

/// A housing at `pos` ticked; its queen looks for flower provider and territory `flowers`.
pub fn want(pos: [i32; 3], flowers: Option<(u8, u8)>, hermit: bool) {
    let seen = TICK.load(Ordering::Relaxed);
    if let Ok(mut w) = WANT.lock() {
        w.insert(pos, Want { flowers, hermit, seen });
    }
}

/// What was last seen around the housing at `pos`.
pub fn get(pos: [i32; 3]) -> Option<Env> {
    ENV.lock().ok()?.get(&pos).map(|(e, _)| e.clone())
}

pub fn tick(host: &mut dyn ServerHost) {
    let now = TICK.fetch_add(1, Ordering::Relaxed);
    if now % 20 != 0 {
        return;
    }
    let wants: Vec<([i32; 3], Want)> = {
        let Ok(mut w) = WANT.lock() else { return };
        w.retain(|_, v| now.saturating_sub(v.seen) <= 200);
        w.iter().map(|(k, v)| (*k, *v)).collect()
    };
    let mut looked = 0;
    for (pos, w) in wants {
        let fresh = ENV.lock().ok().is_some_and(|e| {
            e.get(&pos).is_some_and(|(env, at)| {
                now.saturating_sub(*at) < 100 && (w.flowers.is_none() || env.flowers.map(|(f, t, _)| (f, t)) == w.flowers)
            })
        });
        if fresh {
            continue;
        }
        if looked >= 16 {
            break;
        }
        looked += 1;
        let seen = look(host, pos, &w);
        if let Ok(mut e) = ENV.lock() {
            match seen {
                Some(env) => {
                    e.insert(pos, (env, now));
                }
                None => {
                    e.remove(&pos);
                }
            }
        }
    }
    if let Ok(mut e) = ENV.lock() {
        let live = WANT.lock().map(|w| w.keys().copied().collect::<std::collections::HashSet<_>>()).unwrap_or_default();
        e.retain(|k, _| live.contains(k));
    }
}

/// Forge's FOREST biome type, as near as the game's biomes go.
const FOREST: &[&str] = &[
    "minecraft:forest",
    "minecraft:flower_forest",
    "minecraft:birch_forest",
    "minecraft:old_growth_birch_forest",
    "minecraft:dark_forest",
    "minecraft:pale_garden",
    "minecraft:taiga",
    "minecraft:snowy_taiga",
    "minecraft:old_growth_pine_taiga",
    "minecraft:old_growth_spruce_taiga",
    "minecraft:windswept_forest",
    "minecraft:grove",
    "minecraft:cherry_grove",
    "minecraft:jungle",
    "minecraft:sparse_jungle",
    "minecraft:bamboo_jungle",
];
/// And PLAINS.
const PLAINS: &[&str] = &[
    "minecraft:plains",
    "minecraft:sunflower_plains",
    "minecraft:meadow",
    "minecraft:savanna",
    "minecraft:savanna_plateau",
    "minecraft:windswept_savanna",
];

/// Forestry's flower providers' flowers, by provider (the order of `species::FLOWERS`).
pub fn accepts(provider: u8, block: &str) -> bool {
    const VANILLA: &[&str] = &[
        "minecraft:dandelion",
        "minecraft:poppy",
        "minecraft:blue_orchid",
        "minecraft:allium",
        "minecraft:azure_bluet",
        "minecraft:red_tulip",
        "minecraft:orange_tulip",
        "minecraft:white_tulip",
        "minecraft:pink_tulip",
        "minecraft:oxeye_daisy",
        "minecraft:cornflower",
        "minecraft:lily_of_the_valley",
        "minecraft:torchflower",
        "minecraft:open_eyeblossom",
        "minecraft:closed_eyeblossom",
        "minecraft:sunflower",
        "minecraft:lilac",
        "minecraft:rose_bush",
        "minecraft:peony",
    ];
    let potted = block.strip_prefix("minecraft:potted_").map(|b| format!("minecraft:{b}"));
    let is = |list: &[&str]| list.contains(&block) || potted.as_deref().is_some_and(|p| list.contains(&p));
    match provider {
        0 | 6 => is(VANILLA),
        1 => block == "minecraft:nether_wart",
        2 => is(&["minecraft:cactus"]),
        3 => is(&["minecraft:brown_mushroom", "minecraft:red_mushroom"]),
        // Forestry's End bees wanted a dragon egg; the chorus flower does too here.
        4 => block == "minecraft:dragon_egg" || block == "minecraft:chorus_flower",
        5 => is(&["minecraft:vine", "minecraft:fern", "minecraft:large_fern"]),
        7 => block == "minecraft:wheat",
        8 => matches!(
            block,
            "minecraft:melon_stem" | "minecraft:pumpkin_stem" | "minecraft:attached_melon_stem" | "minecraft:attached_pumpkin_stem"
        ),
        _ => false,
    }
}

/// The blocks a territory spans about `pos` (Forestry's offset of half the area).
fn territory_box(pos: [i32; 3], territory: u8) -> ([i32; 3], [i32; 3]) {
    let t = TERRITORY[usize::from(territory).min(TERRITORY.len() - 1)].1;
    let lo = [pos[0] - t[0] / 2, pos[1] - t[1] / 2, pos[2] - t[2] / 2];
    (lo, [lo[0] + t[0] - 1, lo[1] + t[1] - 1, lo[2] + t[2] - 1])
}

/// Kinds of entity that are not creatures, for the hermits.
fn creature(kind: &str) -> bool {
    const NOT: &[&str] = &[
        "minecraft:item",
        "minecraft:experience_orb",
        "minecraft:player",
        "minecraft:arrow",
        "minecraft:spectral_arrow",
        "minecraft:trident",
        "minecraft:snowball",
        "minecraft:egg",
        "minecraft:ender_pearl",
        "minecraft:item_frame",
        "minecraft:glow_item_frame",
        "minecraft:painting",
        "minecraft:armor_stand",
        "minecraft:falling_block",
        "minecraft:tnt",
        "minecraft:lightning_bolt",
        "minecraft:firework_rocket",
        "minecraft:area_effect_cloud",
        "minecraft:marker",
        "minecraft:interaction",
        "minecraft:leash_knot",
        "minecraft:fishing_bobber",
        "minecraft:experience_bottle",
    ];
    let path = kind.rsplit(':').next().unwrap_or(kind);
    !(NOT.contains(&kind)
        || path.contains("boat")
        || path.contains("raft")
        || path.contains("minecart")
        || path.contains("display")
        || path.contains("fireball")
        || path.contains("potion")
        || path.contains("charge"))
}

fn look(host: &dyn ServerHost, pos: [i32; 3], w: &Want) -> Option<Env> {
    let level: LevelRef = host.levels().list_levels().into_iter().find(|l| {
        crate::is_loaded_at(host, *l, pos) && matches!(crate::block_at(host, *l, pos).as_deref(), Some(APIARY | BEE_HOUSE))
    })?;
    let dimension = level.dimension_id().to_owned();
    let nether = dimension == "minecraft:the_nether";
    let end = dimension == "minecraft:the_end";
    let biome = level.biome_at(host, pos)?;
    let props = level.biome_properties(host, &biome)?;
    let above = [pos[0], pos[1] + 1, pos[2]];
    let flowers = w.flowers.map(|(provider, territory)| {
        let (lo, hi) = territory_box(pos, territory);
        let mut found = false;
        'scan: for y in lo[1]..=hi[1] {
            for x in lo[0]..=hi[0] {
                for z in lo[2]..=hi[2] {
                    if crate::block_at(host, level, [x, y, z]).is_some_and(|b| accepts(provider, &b)) {
                        found = true;
                        break 'scan;
                    }
                }
            }
        }
        (provider, territory, found)
    });
    let alone = !w.hermit || {
        let (lo, hi) = territory_box(pos, w.flowers.map_or(0, |f| f.1));
        let inside = |p: [f64; 3]| (0..3).all(|i| p[i] >= f64::from(lo[i]) && p[i] < f64::from(hi[i] + 1));
        !level.all_entities(host).unwrap_or_default().into_iter().any(|e| {
            e.position(host).is_some_and(inside) && e.kind(host).map(|k| k.id(host)).is_some_and(|k| creature(&k))
        })
    };
    Some(Env {
        temperature: temperature_of(props.temperature, nether),
        humidity: if nether { 0 } else { humidity_of(props.downfall) },
        day: nether || end || level.get_sky_darken(host).is_some_and(|d| d < 4),
        raining: level.is_raining_at(host, above) == Some(true),
        sky: level.can_see_sky(host, above) == Some(true),
        flowers,
        alone,
        nether,
        forest: FOREST.contains(&biome.as_str()),
        plains: PLAINS.contains(&biome.as_str()),
        date: today(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn flowers_by_provider() {
        assert!(accepts(0, "minecraft:poppy"));
        assert!(accepts(0, "minecraft:potted_poppy"));
        assert!(!accepts(0, "minecraft:wheat"));
        assert!(accepts(7, "minecraft:wheat"));
        assert!(accepts(1, "minecraft:nether_wart"));
        assert!(accepts(4, "minecraft:dragon_egg"));
        assert!(accepts(8, "minecraft:attached_pumpkin_stem"));
    }

    #[test]
    fn the_territory_is_centred_as_forestrys() {
        assert_eq!(territory_box([0, 64, 0], 0), ([-4, 61, -4], [4, 66, 4]));
        assert_eq!(territory_box([0, 64, 0], 3), ([-7, 58, -7], [7, 70, 7]));
    }

    #[test]
    fn creatures_are_mobs() {
        assert!(creature("minecraft:cow"));
        assert!(!creature("minecraft:item"));
        assert!(!creature("minecraft:oak_boat"));
    }
}
