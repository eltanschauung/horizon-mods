//! Mobs at home only where they belong, checked every second:
//! - Husks and parched are hurt badly in water or rain, and outside deserts and badlands.
//! - Drowned are hurt out of water (rain will do), and keep to it: they never set out for a beach,
//!   wait in the water for prey on land to come close, and go back once it has got away.
//! - Strays are hurt outside cold biomes, and near anything hot: fire, lava, magma, a lit campfire,
//!   furnace, blast furnace or smoker.
//! Seiga's raised jiang shi (Touhou Items) are spared: they follow her anywhere.

use std::collections::{HashMap, HashSet};
use std::sync::{LazyLock, Mutex};

use mod_api::{EntityPart, EntityRef, EquipmentSlot, Goal, GoalContext, GoalFlags, GoalRegistrar, Host, LevelRef, ServerHost};

pub const DROWNED: &str = "minecraft:drowned";
/// Harm each second.
const HUSK_WET: f32 = 6.0;
const HUSK_AWAY: f32 = 4.0;
const DROWNED_DRY: f32 = 2.0;
const STRAY_WARM: f32 = 3.0;
/// The warmest a cold biome is: taigas and windswept hills are.
const COLD: f32 = 0.3;
/// How far heat reaches a stray, in blocks.
const HEAT_REACH: i32 = 2;
/// How near prey on land must be for a drowned to leave the water, or stay out of it.
const LUNGE: f64 = 4.0;
/// How far a drowned looks for water, and how many look in one second.
const WATER_REACH: i32 = 10;
const LOOKS: usize = 2;
const JIANG_SHI: &str = "thkaguyamod.jiangshi";
const BEACH_GOAL: &str = "DrownedGoToBeachGoal";

#[derive(Clone, Copy, Debug, PartialEq)]
enum Order {
    /// Wait in the water.
    Wait,
    /// Back to the water there.
    Back([f64; 3]),
}

/// What each drowned is to do, by entity id: worked out here, as a goal can't read blocks.
static ORDERS: LazyLock<Mutex<HashMap<u32, Order>>> = LazyLock::new(Default::default);
/// By dimension: the drowned whose beach goal is gone, and those with orders.
static KNOWN: LazyLock<Mutex<HashMap<String, HashSet<u32>>>> = LazyLock::new(Default::default);

fn order(id: u32) -> Option<Order> {
    ORDERS.lock().ok()?.get(&id).copied()
}

/// Whether a biome is a desert by its name, where no tag says so (modded ones).
fn desert_name(id: &str) -> bool {
    let name = id.rsplit(':').next().unwrap_or(id);
    ["desert", "badlands", "mesa", "dune"].iter().any(|w| name.contains(w))
}

fn is_desert(host: &dyn Host, level: LevelRef, biome: &str) -> bool {
    desert_name(biome)
        || ["minecraft:is_badlands", "c:is_desert", "c:is_badlands"].iter().any(|t| level.biome_in_tag(host, biome, t) == Some(true))
}

fn is_cold(temperature: f32, frozen: bool) -> bool {
    frozen || temperature <= COLD
}

/// Whether a block is hot: always, or only while lit.
fn heat(block: &str) -> Option<bool> {
    match block {
        "minecraft:magma_block" | "minecraft:lava" | "minecraft:fire" | "minecraft:soul_fire" | "minecraft:lava_cauldron" => Some(false),
        "minecraft:campfire" | "minecraft:soul_campfire" | "minecraft:furnace" | "minecraft:blast_furnace" | "minecraft:smoker" => Some(true),
        _ => None,
    }
}

fn near_heat(host: &dyn Host, level: LevelRef, at: [i32; 3]) -> bool {
    let r = HEAT_REACH;
    for y in -1..=r {
        for x in -r..=r {
            for z in -r..=r {
                let pos = [at[0] + x, at[1] + y, at[2] + z];
                let Some(when_lit) = level.block(host, pos).and_then(|b| heat(&b.id(host))) else { continue };
                if !when_lit || level.block_property(host, pos, "lit").as_deref() == Some("true") {
                    return true;
                }
            }
        }
    }
    false
}

/// The harm this second does a mob of `kind`, and its damage type.
fn harm(host: &dyn Host, level: LevelRef, e: EntityRef, kind: &str) -> Option<(f32, &'static str)> {
    let at = e.position(host)?.map(|v| v.floor() as i32);
    let wet = || e.is_in_water(host) == Some(true) || level.is_raining_at(host, [at[0], at[1] + 1, at[2]]) == Some(true);
    match kind {
        "minecraft:husk" | "minecraft:parched" => {
            if wet() {
                return Some((HUSK_WET, "minecraft:drown"));
            }
            let biome = level.biome_at(host, at)?;
            (!is_desert(host, level, &biome)).then_some((HUSK_AWAY, "minecraft:generic"))
        }
        DROWNED => (e.is_in_water(host) == Some(false) && !wet()).then_some((DROWNED_DRY, "minecraft:dry_out")),
        "minecraft:stray" => {
            let climate = level.biome_properties(host, &level.biome_at(host, at)?)?;
            (!is_cold(climate.temperature, climate.frozen) || near_heat(host, level, at)).then_some((STRAY_WARM, "minecraft:generic"))
        }
        _ => None,
    }
}

/// What a drowned does: `wet`, it is in water; `prey`, how far its prey on land is (none for prey
/// in the water); `trident`, it can throw from where it is. `Some(true)` waits, `Some(false)` goes
/// back.
fn choose(wet: bool, prey: Option<f64>, trident: bool) -> Option<bool> {
    let close = prey.is_some_and(|d| d <= LUNGE);
    match (wet, prey) {
        _ if close => None,
        (true, Some(_)) if !trident => Some(true),
        (true, _) => None,
        (false, _) => Some(false),
    }
}

/// The nearest water, ring by ring.
fn water_near(host: &dyn Host, level: LevelRef, at: [i32; 3]) -> Option<[f64; 3]> {
    for r in 0..=WATER_REACH {
        for x in -r..=r {
            for z in -r..=r {
                if x.abs().max(z.abs()) != r {
                    continue;
                }
                for y in [0, -1, 1, -2, -3, -4] {
                    let pos = [at[0] + x, at[1] + y, at[2] + z];
                    if level.block(host, pos).is_some_and(|b| b.id(host) == "minecraft:water") {
                        return Some([f64::from(pos[0]) + 0.5, f64::from(pos[1]), f64::from(pos[2]) + 0.5]);
                    }
                }
            }
        }
    }
    None
}

fn direct(host: &dyn Host, level: LevelRef, e: EntityRef, looks: &mut usize) -> Option<Order> {
    let at = e.position(host)?;
    let wet = e.is_in_water(host)?;
    let prey = host.mob(e).and_then(|m| m.target(host)).map(|t| t.entity()).filter(|t| t.is_in_water(host) != Some(true));
    let far = prey.and_then(|t| t.distance_to_sqr(host, at)).map(f64::sqrt);
    let trident = || {
        host.living(e)
            .and_then(|l| l.equipment(host, EquipmentSlot::MainHand))
            .is_some_and(|s| s.item().id(host) == "minecraft:trident")
    };
    if choose(wet, far, wet && far.is_some() && trident())? {
        return Some(Order::Wait);
    }
    // Already on its way: no need to look again.
    if let Some(back @ Order::Back(_)) = order(e.id()) {
        return Some(back);
    }
    if *looks == 0 {
        return None;
    }
    *looks -= 1;
    water_near(host, level, at.map(|v| v.floor() as i32)).map(Order::Back)
}

/// Twice a second for each level; `hurts`, on every other pass.
pub fn scan(host: &mut dyn ServerHost, level: LevelRef, hurts: bool) {
    let mut alive = HashSet::new();
    let mut known = KNOWN.lock().ok().and_then(|mut k| k.remove(level.dimension_id())).unwrap_or_default();
    let mut looks = if hurts { LOOKS } else { 0 };
    for e in level.all_entities(host).unwrap_or_default() {
        let Some(kind) = e.kind(host).map(|k| k.id(host)) else { continue };
        if hurts && kind == crate::nautilus::KIND {
            crate::nautilus::plain(host, e);
            continue;
        }
        if !matches!(kind.as_str(), DROWNED | "minecraft:husk" | "minecraft:parched" | "minecraft:stray") {
            continue;
        }
        if e.tags(host).is_some_and(|t| t.iter().any(|t| t == JIANG_SHI)) {
            continue;
        }
        if kind == DROWNED {
            let id = e.id();
            alive.insert(id);
            if known.insert(id)
                && let Some(mob) = host.mob(e)
            {
                let _ = mob.remove_goal(host, BEACH_GOAL);
            }
            let order = direct(host, level, e, &mut looks);
            if let Ok(mut orders) = ORDERS.lock() {
                match order {
                    Some(o) => orders.insert(id, o),
                    None => orders.remove(&id),
                };
            }
        }
        if hurts && let Some((amount, how)) = harm(host, level, e, &kind) {
            let _ = e.hurt(host, how, amount, None, None);
        }
    }
    if let Ok(mut orders) = ORDERS.lock() {
        known.iter().filter(|id| !alive.contains(id)).for_each(|id| {
            orders.remove(id);
        });
    }
    known.retain(|id| alive.contains(id));
    if let Ok(mut k) = KNOWN.lock() {
        k.insert(level.dimension_id().to_owned(), known);
    }
}

/// Drowned get [`KeepToWater`], ahead of their attacks.
pub struct DrownedGoals;

#[mod_api::horizon_part]
impl EntityPart for DrownedGoals {
    fn register_goals(&self, goals: &mut GoalRegistrar<'_>) {
        goals.add_goal(0, KeepToWater::default());
    }
}

/// Follows its [`Order`]: holds the drowned's movement while it waits or goes back.
#[derive(Default)]
struct KeepToWater {
    ticks: u32,
}

impl KeepToWater {
    fn follow(&self, cx: &mut GoalContext<'_>) {
        match order(cx.mob().entity().id()) {
            Some(Order::Back(at)) => {
                cx.move_to(at, 1.2);
            }
            _ => cx.stop_navigation(),
        }
    }
}

impl Goal for KeepToWater {
    fn flags(&self) -> GoalFlags {
        GoalFlags::MOVE
    }
    fn can_use(&mut self, cx: &mut GoalContext<'_>) -> bool {
        order(cx.mob().entity().id()).is_some()
    }
    fn start(&mut self, cx: &mut GoalContext<'_>) {
        self.ticks = 0;
        self.follow(cx);
    }
    fn tick(&mut self, cx: &mut GoalContext<'_>) {
        self.ticks += 1;
        if self.ticks % 10 == 0 {
            self.follow(cx);
        }
    }
    fn stop(&mut self, cx: &mut GoalContext<'_>) {
        cx.stop_navigation();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn deserts_and_badlands_are_a_husks_home() {
        for home in ["minecraft:desert", "minecraft:badlands", "minecraft:eroded_badlands", "biomesoplenty:lush_desert"] {
            assert!(desert_name(home), "{home}");
        }
        for away in ["minecraft:plains", "minecraft:savanna", "minecraft:beach", "desert_mod:swamp"] {
            assert!(!desert_name(away), "{away}");
        }
    }

    #[test]
    fn cold_is_snow_and_taiga() {
        assert!(is_cold(0.0, false) && is_cold(0.25, false) && is_cold(0.5, true));
        assert!(!is_cold(0.5, false) && !is_cold(0.8, false) && !is_cold(2.0, false));
    }

    #[test]
    fn furnaces_are_hot_only_when_lit() {
        assert_eq!(heat("minecraft:furnace"), Some(true));
        assert_eq!(heat("minecraft:magma_block"), Some(false));
        assert_eq!(heat("minecraft:torch"), None);
    }

    #[test]
    fn a_drowned_leaves_the_water_only_for_close_prey() {
        assert_eq!(choose(true, None, false), None, "it swims as it likes");
        assert_eq!(choose(true, Some(10.0), false), Some(true));
        assert_eq!(choose(true, Some(10.0), true), None, "it throws its trident");
        assert_eq!(choose(true, Some(3.0), false), None);
        assert_eq!(choose(false, Some(3.0), false), None);
        assert_eq!(choose(false, Some(10.0), true), Some(false));
        assert_eq!(choose(false, None, false), Some(false));
    }
}
