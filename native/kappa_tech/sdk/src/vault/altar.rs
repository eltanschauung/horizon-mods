//! The Vault Altar, after Vault Hunters': a Vault Rock put on it asks for four things (one to
//! gather, one from mobs, one farmed and one more), which it pulls in from the ground near it or
//! takes from the hand. With all of them it waits for redstone, and five seconds later its rock
//! is a Vault Crystal. What it asks for is Vault Hunters' own list, dearer with each crystal.
//!
//! Used by someone who lost their things in a vault, a Vault Rock brings those back first.

use std::sync::LazyLock;

use mod_api::{BlockClick, ItemEntityRef, LevelRef, ServerHost, Text};

use super::rooms::{mix, mix_at};
use super::{Asks, store};

pub const ALTAR: &str = "kappa_tech:vault_altar";
pub const ROCK: &str = "kappa_tech:vault_rock";
pub const CRYSTAL: &str = "kappa_tech:vault_crystal";
/// How far it pulls items from, and how long it takes to make a crystal.
const REACH: f64 = 8.0;
const INFUSION_TICKS: u32 = 100;

/// A line of the list: from which level, its pool, weight, least and most, how it grows, the items.
struct Line {
    level: u32,
    pool: &'static str,
    weight: u32,
    min: u32,
    max: u32,
    scale: f32,
    items: Vec<&'static str>,
}

static LIST: LazyLock<Vec<Line>> = LazyLock::new(|| {
    include_str!("altar.txt")
        .lines()
        .filter_map(|l| {
            let mut f = l.split('\t');
            Some(Line {
                level: f.next()?.parse().ok()?,
                pool: f.next()?,
                weight: f.next()?.parse().ok()?,
                min: f.next()?.parse().ok()?,
                max: f.next()?.parse().ok()?,
                scale: f.next()?.parse().ok()?,
                items: f.next()?.split(',').collect(),
            })
        })
        .collect()
});

/// What is asked of someone who has won `level` vaults and made `made` crystals: each of the
/// list's pools gives one thing, four times the list's amount and a tenth more for each crystal.
pub fn ask(level: u32, made: u32, roll: u64) -> Vec<(String, u32)> {
    let tier = LIST.iter().map(|l| l.level).filter(|l| *l <= level).max().unwrap_or(0);
    let mut pools: Vec<&str> = Vec::new();
    for line in LIST.iter().filter(|l| l.level == tier) {
        if !pools.contains(&line.pool) {
            pools.push(line.pool);
        }
    }
    let mut asks: Vec<(String, u32)> = Vec::new();
    for (i, pool) in pools.iter().enumerate() {
        let roll = mix(roll, i as u64);
        let lines: Vec<&Line> = LIST.iter().filter(|l| l.level == tier && l.pool == *pool).collect();
        let total: u32 = lines.iter().map(|l| l.weight).sum();
        let mut at = (roll % u64::from(total.max(1))) as u32;
        let Some(line) = lines.iter().find(|l| {
            let here = at < l.weight;
            at = at.saturating_sub(l.weight);
            here
        }) else {
            continue;
        };
        let item = line.items[(mix(roll, 11) % line.items.len() as u64) as usize];
        let base = line.min + (mix(roll, 12) % u64::from(line.max.saturating_sub(line.min) + 1)) as u32;
        let count = (base as f32 * 4.0 * (1.0 + 0.1 * made as f32 * line.scale)).ceil() as u32;
        let item = format!("minecraft:{item}");
        match asks.iter_mut().find(|a| a.0 == item) {
            Some(same) => same.1 += count,
            None => asks.push((item, count.clamp(1, 640))),
        }
    }
    asks
}

fn name(item: &str) -> String {
    let id = item.rsplit(':').next().unwrap_or(item);
    id.split('_')
        .map(|w| {
            let mut c = w.chars();
            c.next().map_or_else(String::new, |f| f.to_uppercase().chain(c).collect())
        })
        .collect::<Vec<_>>()
        .join(" ")
}

impl Asks {
    fn done(&self) -> bool {
        self.needs.iter().all(|n| n.2 >= n.1)
    }

    fn lines(&self) -> String {
        self.needs.iter().map(|(i, n, have)| format!("{}{} {have}/{n}§r", if have >= n { "§a" } else { "§e" }, name(i))).collect::<Vec<_>>().join(", ")
    }
}

/// A right-click on the altar.
pub fn click_block(host: &mut dyn ServerHost, click: &BlockClick<'_>) -> Option<()> {
    let player = host.player(click.player)?;
    let level = player.level(host)?;
    if crate::block_at(host, level, click.pos)? != ALTAR {
        return None;
    }
    let held = click.stack.map(|s| (s.item().id(host), s.count()));
    let key = (level.dimension_id().to_owned(), click.pos);
    let asks = store(host, |s| (s.altars.get(&key).cloned(), false)).flatten();
    if asks.is_none() && held.as_ref().is_none_or(|h| h.0 != ROCK) && held.is_some() {
        return None;
    }
    if !crate::fresh_click(click.player) {
        return Some(());
    }
    let Some(mut asks) = asks else {
        if held.is_none() {
            let lost = super::lost::has(host, click.player);
            crate::action_bar(host, click.player, if lost { "Use a Vault Rock here to bring back what you lost in the vault" } else { "Use a Vault Rock to begin a Vault Crystal" });
            return Some(());
        }
        if !crate::take_from_hand(host, click.player, click.hand) {
            return Some(());
        }
        if super::lost::has(host, click.player) {
            super::lost::bring_back(host, click.player, level, click.pos);
            crate::sound(host, level, click.pos, "minecraft:block.respawn_anchor.deplete", 1.0, 1.2);
            crate::action_bar(host, click.player, "What you lost in the vault is back");
            return Some(());
        }
        let roll = mix_at(mix(super::now(), click.player as u64), click.pos);
        let asks = store(host, |s| {
            let who = s.hunters.entry(click.player).or_default();
            let needs = ask(who.won, who.crystals, roll).into_iter().map(|(i, n)| (i, n, 0)).collect();
            let asks = Asks { player: click.player, needs, infusing: 0 };
            s.altars.insert(key, asks.clone());
            (asks, true)
        })?;
        crate::sound(host, level, click.pos, "minecraft:block.respawn_anchor.charge", 1.0, 0.8);
        tell(host, click.player, format!("The altar asks for {}. Click them in, or drop them near it.", asks.lines()));
        return Some(());
    };
    // Something it still asks for, in hand: as many as it needs go in.
    if let Some((item, count)) = held
        && let Some(need) = asks.needs.iter_mut().find(|n| n.0 == item && n.2 < n.1)
    {
        let mut taken = 0;
        while taken < count && need.2 < need.1 && crate::take_from_hand(host, click.player, click.hand) {
            need.2 += 1;
            taken += 1;
        }
        store(host, |s| {
            s.altars.insert(key, asks.clone());
            ((), true)
        });
        crate::sound(host, level, click.pos, "minecraft:entity.item.pickup", 0.6, 0.8);
    }
    let line = match (asks.infusing > 0, asks.done()) {
        (true, _) => "The crystal is forming".to_owned(),
        (_, true) => "§aAll there.§r Power the altar with redstone".to_owned(),
        _ => asks.lines(),
    };
    crate::action_bar(host, click.player, line);
    Some(())
}

fn tell(host: &mut dyn ServerHost, player: u128, line: String) {
    if let Some(p) = host.player(player) {
        let _ = p.tell(host, Text::literal(line));
    }
}

/// Every ten ticks: each working altar whose chunk is loaded pulls in what it asks for, and one
/// with redstone makes its crystal.
pub fn tick(host: &mut dyn ServerHost) {
    let Some(altars) = store(host, |s| (s.altars.iter().map(|(k, a)| (k.clone(), a.clone())).collect::<Vec<_>>(), false)) else { return };
    if altars.is_empty() {
        return;
    }
    let levels = crate::levels_played(host);
    for ((dimension, pos), mut asks) in altars {
        let Some(level) = levels.iter().find(|l| l.dimension_id() == dimension).copied() else { continue };
        if !crate::is_loaded_at(host, level, pos) {
            continue;
        }
        let key = (dimension, pos);
        if crate::block_at(host, level, pos).as_deref() != Some(ALTAR) {
            // Broken some way no hook saw: its rock and what it took drop there.
            spill(host, level, pos, &asks);
            store(host, |s| (s.altars.remove(&key), true));
            continue;
        }
        let before = (asks.needs.clone(), asks.infusing);
        if !asks.done() {
            pull(host, level, pos, &mut asks);
            if asks.done() {
                crate::sound(host, level, pos, "minecraft:block.beacon.activate", 1.0, 1.4);
                crate::action_bar(host, asks.player, "The Vault Altar has all it asked for: power it with redstone");
            }
        } else if asks.infusing > 0 || level.has_neighbor_signal(host, pos) {
            asks.infusing += 10;
            crate::sound(host, level, pos, "minecraft:block.amethyst_block.chime", 1.0, 0.6 + asks.infusing as f32 / 100.0);
            if asks.infusing >= INFUSION_TICKS {
                if let Some(stack) = crate::stack_of(host, CRYSTAL) {
                    crate::drop_stack(host, level, pos, stack);
                }
                crate::sound(host, level, pos, "minecraft:block.end_portal.spawn", 0.5, 1.5);
                store(host, |s| {
                    s.altars.remove(&key);
                    s.hunters.entry(asks.player).or_default().crystals += 1;
                    ((), true)
                });
                continue;
            }
        }
        if before != (asks.needs.clone(), asks.infusing) {
            store(host, |s| {
                s.altars.insert(key, asks);
                ((), true)
            });
        }
    }
}

/// The items on the ground near the altar that it still asks for.
fn pull(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], asks: &mut Asks) {
    let at = crate::middle(pos);
    let near = level.entities_in(host, at.map(|c| c - REACH), at.map(|c| c + REACH)).unwrap_or_default();
    let mut took = false;
    for entity in near {
        let item = ItemEntityRef::new(entity);
        let Some(mut stack) = item.stack(host) else { continue };
        let id = stack.item().id(host);
        let Some(need) = asks.needs.iter_mut().find(|n| n.0 == id && n.2 < n.1) else { continue };
        let take = stack.count().min(need.1 - need.2);
        // Gone from the ground first; counted only when it is.
        let gone = if take == stack.count() {
            entity.remove(host, mod_api::RemovalReason::Discarded)
        } else {
            let left = stack.count() - take;
            stack.set_count(left).is_ok() && item.set_stack(host, stack) == Ok(true)
        };
        if gone {
            need.2 += take;
            took = true;
        }
    }
    if took {
        crate::sound(host, level, pos, "minecraft:entity.item.pickup", 0.6, 0.8);
    }
}

fn spill(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], asks: &Asks) {
    let mut items: Vec<(&str, u32)> = vec![(ROCK, 1)];
    items.extend(asks.needs.iter().map(|(i, _, have)| (i.as_str(), *have)));
    for (item, mut count) in items {
        while count > 0 {
            let Some(mut stack) = crate::stack_of(host, item) else { break };
            let n = count.min(64);
            // What doesn't stack to 64 goes down one by one.
            let n = if stack.set_count(n).is_ok() { n } else { 1 };
            crate::drop_stack(host, level, pos, stack);
            count -= n;
        }
    }
}

/// The altar at `pos` broken: its rock and what it had taken drop.
pub fn broken(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3]) {
    let key = (level.dimension_id().to_owned(), pos);
    if let Some(asks) = store(host, |s| {
        let gone = s.altars.remove(&key);
        let changed = gone.is_some();
        (gone, changed)
    })
    .flatten()
    {
        spill(host, level, pos, &asks);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_asks_for_a_thing_of_each_kind() {
        for level in [0, 9, 10, 25, 60, 200] {
            for roll in 0..50 {
                let asks = ask(level, 0, mix(7, roll));
                assert!((2..=8).contains(&asks.len()), "{asks:?}");
                assert!(asks.iter().all(|(i, n)| i.starts_with("minecraft:") && (1..=1280).contains(n)), "{asks:?}");
            }
        }
    }

    #[test]
    fn more_crystals_cost_more() {
        let total = |made| ask(0, made, 42).iter().map(|a| a.1).sum::<u32>();
        assert!(total(10) > total(0));
        assert_eq!(ask(0, 3, 42), ask(0, 3, 42));
    }

    #[test]
    fn names_read_well() {
        assert_eq!(name("minecraft:dark_oak_leaves"), "Dark Oak Leaves");
    }
}
