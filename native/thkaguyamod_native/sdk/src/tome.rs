//! Patchouli's Grimoire, a Lunatic item that asks here with tags. Hold use and let go: a fan of
//! danmaku, stronger the longer the use key was held down; the first two seconds are free (Gensokyo
//! Flight's usual charge), and each second after, up to eight, adds a quarter for a little VEXP or
//! experience and food. Sneak and use: a weakened spell card at random, weighted hard to levels 1 and 2, paid in
//! heart PE (always needed) and food in random amounts that grow with the card's level, and one
//! level (or two of VEXP first);
//! cards above level 2 also cost health, a heart for each level past 2. Once a card is declared the
//! book gives no other for 60 seconds; a card runs half its real time, and sneaking never charges. Danmaku enchantments on the book make the high cards likelier
//! and every card cheaper. A card she copied from an enemy (`study`) comes before a random one.

use std::collections::HashMap;
use std::sync::{LazyLock, Mutex};

use mod_api::{Hand, ItemPlace, ItemStack, ServerHost, Text};

use crate::gen_info::{GEN, GenInfo};
use crate::items::{color, sound};
use crate::sdk::{Caster, SpellHost};
use crate::seiga::{has_tag, hunger, pay_levels, pe_boost};
use crate::shot::{form, shot_full};
use crate::vec::{V3, angle, v3};

pub const ITEM: &str = "lunatic:patchouli_grimoire";
/// Alice's Grimoire: the same danmaku. Her sneaking use is Alice Dolls' (a phantom doll).
pub const ALICE_ITEM: &str = "lunatic:alice_grimoire";
pub const FIRE_TAG: &str = "thkaguyamod.tome_fire";
pub const CARD_TAG: &str = "thkaguyamod.tome_card";
const PE_LEVEL_TAG: &str = "gensokyo_flight.pe_level.";
/// What her heart holds when full.
const PE_MAX_TAG: &str = "gensokyo_flight.pe_max.";
const PE_COST_TAG: &str = "gensokyo_flight.pe_cost.";
const ENCHANTS: [&str; 4] =
    ["alice_dolls_native:speedy", "alice_dolls_native:enders_ender", "alice_dolls_native:impeding", "alice_dolls_native:powerful"];

const FREE_TICKS: u32 = 40;
const STEP_TICKS: u32 = 20;
pub const MAX_STEPS: u32 = 8;
const STEP_BONUS: f32 = 0.25;
const STEP_TENTHS: u32 = 2;
const STEP_LEVELS: f32 = 0.1;
const SHOT_TENTHS: u32 = 4;
const SHOT_LEVELS: f32 = 0.2;
const SHOTS: i32 = 5;
const SPREAD: f32 = 7.0;
const DAMAGE: f32 = 2.8;
const COLORS: [u8; 5] = [color::RED, color::BLUE, color::GREEN, color::YELLOW, color::PURPLE];
/// Chance of each card level, 1 to 5, from a plain book.
const WEIGHTS: [f32; 5] = [62.0, 32.0, 4.0, 1.5, 0.5];
/// How much each enchantment level favours each level above the first.
const FAVOUR: f32 = 0.6;
pub const CARD_WEAK: f32 = 0.5;
/// Between one card and the next.
const CARD_COOLDOWN: std::time::Duration = std::time::Duration::from_secs(60);
/// Health each card level past 2 costs: a heart.
const HEALTH_PER_LEVEL: f32 = 2.0;
/// Every card's price in experience: one whole level, or first two whole levels of VEXP.
const CARD_LEVELS: f32 = 1.0;
const CARD_VEXP_TENTHS: u32 = 20;
/// The shortest a grimoire card runs.
const MIN_CARD_TICKS: i32 = 40;

/// Per player: ticks the book has been held, the charge steps bought, the tick they last fired.
static HELD: LazyLock<Mutex<HashMap<u128, (u32, u32)>>> = LazyLock::new(Default::default);
/// Per player: when their last card was declared.
static LAST_CARD: LazyLock<Mutex<HashMap<u128, std::time::Instant>>> = LazyLock::new(Default::default);
/// Per player: when the book last fired; a held use key repeats, so shots keep [`FIRE_GAP`] apart.
static LAST_FIRE: LazyLock<Mutex<HashMap<u128, std::time::Instant>>> = LazyLock::new(Default::default);
const FIRE_GAP: std::time::Duration = std::time::Duration::from_millis(500);
static ROLLS: Mutex<u64> = Mutex::new(0x9e37_79b9_7f4a_7c15);

fn roll() -> f32 {
    let Ok(mut r) = ROLLS.lock() else { return 0.5 };
    let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| u64::from(d.subsec_nanos()));
    *r = r.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407 ^ nanos);
    ((*r >> 40) as f32) / ((1u64 << 24) as f32)
}

fn book(host: &mut dyn ServerHost, p: &Caster) -> Option<ItemStack> {
    let stack = (ItemPlace::PlayerHand { player: p.uuid, hand: Hand::Main }).stack(host)?;
    ([ITEM, ALICE_ITEM].contains(&stack.item().id(host).as_str()) && !crate::endure::spent(host, &stack)).then_some(stack)
}

fn enchant_levels(host: &dyn ServerHost, stack: &ItemStack) -> u32 {
    ENCHANTS.iter().map(|id| crate::enchants::level(host, stack, id)).sum()
}

/// The card level, 1 to 5, a roll of 0 to 1 gives with `levels` of danmaku enchantments.
pub fn pick_level(roll: f32, levels: u32) -> i32 {
    let w: Vec<f32> = WEIGHTS.iter().enumerate().map(|(i, w)| w * (1.0 + FAVOUR * levels as f32).powi(i as i32)).collect();
    let total: f32 = w.iter().sum();
    let mut at = roll.clamp(0.0, 0.999_999) * total;
    for (i, w) in w.iter().enumerate() {
        if at < *w {
            return i as i32 + 1;
        }
        at -= w;
    }
    5
}

/// The health a card of `level` costs, after the enchantments' `cut`.
pub fn health_cost(level: i32, cut: f32) -> f32 {
    ((level - 2).max(0) as f32 * HEALTH_PER_LEVEL * cut * 2.0).ceil() / 2.0
}

/// How long a grimoire card runs: half the real card's time, so its firing ends early, but never
/// under two seconds (or the card's own length), so a card's wind-up is kept.
pub fn card_end(end: i32) -> i32 {
    (end / 2).max(MIN_CARD_TICKS).min(end)
}

/// What enchantments take off every price: an eighth a level, at most half.
pub fn cheaper(levels: u32) -> f32 {
    (1.0 - 0.125 * levels as f32).max(0.5)
}

fn card_of(level: i32, roll: f32) -> Option<&'static GenInfo> {
    let near = (0..5).map(|d| level - d).chain((1..5).map(|d| level + d)).find(|l| GEN.iter().any(|g| g.need == *l))?;
    let pool: Vec<&GenInfo> = GEN.iter().filter(|g| g.need == near).collect();
    pool.get(((roll * pool.len() as f32) as usize).min(pool.len() - 1)).copied()
}

fn pe_tag(host: &dyn ServerHost, me: u32, tag: &str) -> Option<i32> {
    host.entity(me)?.tags(host)?.iter().find_map(|t| t.strip_prefix(tag).and_then(|n| n.parse().ok()))
}

pub(crate) fn pe_now(host: &dyn ServerHost, me: u32) -> i32 {
    pe_tag(host, me, PE_LEVEL_TAG).unwrap_or(0)
}

pub(crate) fn pe_full(host: &dyn ServerHost, me: u32) -> f32 {
    pe_tag(host, me, PE_MAX_TAG).unwrap_or(60) as f32
}

fn fire(host: &mut dyn ServerHost, p: &Caster, steps: u32) {
    let me = p.entity_id as u32;
    if !pay_levels(host, p, SHOT_TENTHS, SHOT_LEVELS) {
        host.action_bar(p.uuid, Text::literal("Needs experience or VEXP"));
        return;
    }
    let damage = DAMAGE * (1.0 + STEP_BONUS * steps as f32) * pe_boost(host, me);
    let from = V3::from_array(p.position) + v3(0.0, f64::from(p.eye_height), 0.0) + angle(p.yaw, p.pitch) * 0.8;
    let tint = COLORS[((roll() * COLORS.len() as f32) as usize).min(COLORS.len() - 1)];
    let size = 0.3 + 0.05 * steps as f32;
    crate::fire_now(&p.dimension, me, |f| {
        for i in 0..SHOTS {
            let yaw = p.yaw + (i - SHOTS / 2) as f32 * SPREAD;
            f.shot(from, angle(yaw, p.pitch), 0.0, 1.6, 2.0, 0.0, V3::ZERO, shot_full(form::STAR, tint, size, damage, 0, 60, 0));
        }
    });
    sound(host, p, "minecraft:entity.evoker.cast_spell", 1.6);
    crate::endure::wear(host, p, Hand::Main);
}

fn card(host: &mut dyn ServerHost, p: &Caster, stack: &ItemStack) {
    if stack.item().id(host) != ITEM {
        return;
    }
    let me = p.entity_id as u32;
    let creative = p.free || p.game_mode == 1;
    let since = LAST_CARD.lock().ok().and_then(|l| l.get(&p.uuid).map(|t| t.elapsed()));
    if let Some(since) = since.filter(|s| !p.rested && *s < CARD_COOLDOWN) {
        let left = (CARD_COOLDOWN - since).as_secs() + 1;
        host.action_bar(p.uuid, Text::literal(format!("The grimoire's next card is ready in {left} s")));
        return;
    }
    let levels = enchant_levels(host, stack);
    if let Some(copy) = crate::study::held(host, p) {
        if crate::study::cast(host, p, copy, cheaper(levels)) {
            LAST_CARD.lock().ok().map(|mut l| l.insert(p.uuid, std::time::Instant::now()));
            crate::endure::wear(host, p, Hand::Main);
        }
        return;
    }
    let need = pick_level(roll(), levels);
    let Some(info) = card_of(need, roll()) else { return };
    let cut = cheaper(levels);
    let n = info.need.max(1) as f32;
    let pe = (n * (1.0 + 1.5 * roll()) * cut * 10.0).ceil() as u32;
    let xp = CARD_LEVELS;
    let food = (n * (2.0 + 4.0 * roll()) * cut).ceil() as i32;
    let health = health_cost(info.need, cut);
    if !creative {
        if health > 0.0 && p.health <= health {
            host.action_bar(p.uuid, Text::literal(format!("{} needs more than {:.1} hearts", info.name, health / 2.0)));
            return;
        }
        let have = pe_now(host, me);
        if have <= 0 {
            host.action_bar(p.uuid, Text::literal("The grimoire needs PE from your heart"));
            return;
        }
        if (have as f32) < pe as f32 / 10.0 {
            host.action_bar(p.uuid, Text::literal(format!("{} needs {:.1} PE", info.name, pe as f32 / 10.0)));
            return;
        }
        if !pay_levels(host, p, CARD_VEXP_TENTHS, xp) {
            host.action_bar(p.uuid, Text::literal(format!("{} needs 2 levels of VEXP or 1 level", info.name)));
            return;
        }
    }
    if !crate::tome_cast(host, p, info) {
        host.action_bar(p.uuid, Text::literal("A spell card is already declared"));
        return;
    }
    LAST_CARD.lock().ok().map(|mut l| l.insert(p.uuid, std::time::Instant::now()));
    if !creative {
        hunger(host, p, food);
        if health > 0.0
            && let Some(l) = host.entity(me).and_then(|e| host.living(e))
        {
            let _ = l.set_health(host, (p.health - health).max(1.0));
        }
        if let Some(e) = host.entity(me) {
            let _ = e.add_tag(host, &format!("{PE_COST_TAG}{pe}"));
        }
    }
    let hearts = if health > 0.0 { format!(", {:.1} hearts", health / 2.0) } else { String::new() };
    host.action_bar(p.uuid, Text::literal(format!("{} (level {}, weakened): {:.1} PE, 1 level or 2 VEXP{hearts}", info.name, info.need, pe as f32 / 10.0)));
    sound(host, p, "minecraft:entity.illusioner.cast_spell", 1.0);
    crate::endure::wear(host, p, Hand::Main);
}

/// Each tick: the book's charge, and what was asked of it.
pub fn tick(host: &mut dyn ServerHost) {
    for p in host.casters() {
        let me = p.entity_id as u32;
        let fire_asked = has_tag(host, me, FIRE_TAG);
        let card_asked = has_tag(host, me, CARD_TAG);
        for (asked, tag) in [(fire_asked, FIRE_TAG), (card_asked, CARD_TAG)] {
            if asked && let Some(e) = host.entity(me) {
                let _ = e.remove_tag(host, tag);
            }
        }
        let Some(stack) = book(host, &p) else {
            HELD.lock().ok().map(|mut h| h.remove(&p.uuid));
            continue;
        };
        let (mut held, mut steps) = HELD.lock().ok().and_then(|h| h.get(&p.uuid).copied()).unwrap_or((0, 0));
        let living = host.entity(me).and_then(|e| host.living(e));
        let using = living.is_some_and(|l| {
            l.used_item_hand(host) == Some(Hand::Main) && l.item_use_remaining(host).is_some_and(|r| r > 0)
        });
        if !using && !fire_asked {
            HELD.lock().ok().map(|mut h| h.remove(&p.uuid));
            if card_asked {
                card(host, &p, &stack);
            }
            continue;
        }
        let charging = using && !p.sneaking;
        if charging {
            held += 1;
        }
        if charging && held > FREE_TICKS && (held - FREE_TICKS) % STEP_TICKS == 0 && steps < MAX_STEPS {
            if p.game_mode == 1 || pay_levels(host, &p, STEP_TENTHS, STEP_LEVELS) {
                steps += 1;
                if p.game_mode != 1 {
                    hunger(host, &p, 4);
                }
                host.action_bar(p.uuid, Text::literal(format!("Grimoire charged: +{}%", (steps as f32 * STEP_BONUS * 100.0) as i32)));
            }
        }
        let ready = LAST_FIRE.lock().ok().is_none_or(|l| l.get(&p.uuid).is_none_or(|t| t.elapsed() >= FIRE_GAP));
        if fire_asked && ready {
            LAST_FIRE.lock().ok().map(|mut l| l.insert(p.uuid, std::time::Instant::now()));
            fire(host, &p, steps);
            held = 0;
            steps = 0;
        }
        if card_asked {
            card(host, &p, &stack);
        }
        HELD.lock().ok().map(|mut h| h.insert(p.uuid, (held, steps)));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_plain_book_mostly_gives_level_one() {
        assert_eq!(pick_level(0.0, 0), 1);
        assert_eq!(pick_level(0.61, 0), 1);
        assert_eq!(pick_level(0.63, 0), 2);
        assert_eq!(pick_level(0.999, 0), 5);
    }

    #[test]
    fn past_level_two_is_rare_and_costs_health() {
        let past_two = (0..10000).filter(|i| pick_level(*i as f32 / 10000.0, 0) >= 3).count();
        assert!(past_two <= 600, "{past_two}");
        assert_eq!(health_cost(1, 1.0), 0.0);
        assert_eq!(health_cost(2, 1.0), 0.0);
        assert_eq!(health_cost(3, 1.0), 2.0);
        assert_eq!(health_cost(5, 1.0), 6.0);
        assert_eq!(health_cost(5, 0.5), 3.0);
    }

    #[test]
    fn grimoire_cards_run_half_as_long_but_keep_their_wind_up() {
        assert_eq!(card_end(109), 54);
        assert_eq!(card_end(200), 100);
        assert_eq!(card_end(60), 40);
        assert_eq!(card_end(30), 30);
    }

    #[test]
    fn enchantments_favour_high_cards_and_cut_costs() {
        let high = |levels| (0..1000).filter(|i| pick_level(*i as f32 / 1000.0, levels) >= 4).count();
        assert!(high(3) > high(0) * 3);
        assert!(cheaper(2) < cheaper(0));
        assert_eq!(cheaper(10), 0.5);
    }

    #[test]
    fn every_level_finds_a_card() {
        for l in 1..=5 {
            assert!(card_of(l, 0.5).is_some());
        }
    }
}
