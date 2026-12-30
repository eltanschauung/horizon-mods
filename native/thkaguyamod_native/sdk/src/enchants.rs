//! Touhou Little Maid's danmaku enchantments, which Alice Dolls registers, on the shots fired here.
//! This mod's shots are its own, not the game's projectiles, so Alice can't reach them: while a
//! player fires from an item, what that item carries is read here and goes with each shot.
//!
//! - Speedy Danmaku (`alice_dolls_native:speedy`, I-II): twice as fast at I, three times at II; on
//!   anything but a gohei, only I works.
//! - Ender's Ender (`alice_dolls_native:enders_ender`): the shot hurts endermen as magic, which
//!   they don't teleport from, in place of the thrown hit they dodge.
//!
//! Impeding Danmaku is Alice's own: it slows on the hit, whatever fired it.

use std::cell::Cell;

use mod_api::{Hand, Host, ItemPlace, ItemResource, ItemStack, ServerHost, Tag};

use crate::sdk::Caster;
use crate::shot::Shot;

pub const SPEEDY: &str = "alice_dolls_native:speedy";
pub const ENDERS_ENDER: &str = "alice_dolls_native:enders_ender";
/// The goheis here: Speedy works on them at II (Alice's gohei tag).
pub const GOHEIS: [&str; 3] = ["thkaguyamod:hakurei_gohei", "thkaguyamod:miko_stick", "thkaguyamod:maid_gohei"];

/// What the shots fired now carry.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Boost {
    /// How many times faster they fly.
    pub speed: f64,
    pub ender: bool,
    /// How many times harder they hit: Junko's charge.
    pub power: f32,
}

impl Boost {
    pub const NONE: Boost = Boost { speed: 1.0, ender: false, power: 1.0 };

    pub fn of_levels(gohei: bool, speedy: u32, enders_ender: u32) -> Boost {
        let cap = if gohei { 2 } else { 1 };
        Boost { speed: f64::from(speedy.min(cap) + 1), ender: enders_ender > 0, power: 1.0 }
    }

    /// `shot`, as fired with these.
    pub fn apply(self, shot: &mut Shot) {
        if self.speed != 1.0 {
            shot.motion = shot.motion * self.speed;
            shot.first_speed *= self.speed;
            shot.limit *= self.speed;
            shot.accel *= self.speed;
        }
        shot.ender |= self.ender;
        shot.damage *= self.power;
    }
}

thread_local! {
    static NOW: Cell<Boost> = const { Cell::new(Boost::NONE) };
}

/// What `fire_now` gives the shots it fires.
pub fn current() -> Boost {
    NOW.with(Cell::get)
}

/// While it lives, what is fired carries the enchantments on `item` in a hand of `p`.
pub struct Scope(Boost);

impl Drop for Scope {
    fn drop(&mut self) {
        NOW.with(|now| now.set(self.0));
    }
}

fn set(boost: Boost) -> Scope {
    Scope(NOW.with(|now| now.replace(boost)))
}

/// The enchantments on `item`, held by `p` (the main hand if it is there, else the off hand), for
/// what is fired until the scope ends.
pub fn scope(host: &mut dyn ServerHost, p: &Caster, item: &str) -> Scope {
    let stack = [Hand::Main, Hand::Off].into_iter().find_map(|hand| {
        let stack = (ItemPlace::PlayerHand { player: p.uuid, hand }).stack(host)?;
        (crate::moved::id(host, &stack) == item).then_some(stack)
    });
    let boost = stack.map_or(Boost::NONE, |stack| {
        Boost::of_levels(GOHEIS.contains(&item), level(host, &stack, SPEEDY), level(host, &stack, ENDERS_ENDER))
    });
    set(boost)
}

/// While it lives, what is fired also hits `power` times as hard.
pub fn empower(power: f32) -> Scope {
    let was = current();
    set(Boost { power: was.power * power, ..was })
}

/// The level of the enchantment `id` on `stack`.
pub fn level(host: &dyn Host, stack: &ItemStack, id: &str) -> u32 {
    let Some(key) = mod_api::ComponentId::new("minecraft:enchantments") else { return 0 };
    let Some(Tag::Compound(c)) = ItemResource::of(stack).value(host, &key) else { return 0 };
    let levels = match c.get(&"levels".into()) {
        Some(Tag::Compound(levels)) => levels.clone(),
        _ => c,
    };
    match levels.get(&id.into()) {
        Some(Tag::Int(n)) => (*n).max(0) as u32,
        Some(Tag::Short(n)) => (*n).max(0) as u32,
        Some(Tag::Byte(n)) => (*n).max(0) as u32,
        _ => 0,
    }
}

/// The harm a shot does to an entity of `kind`: thrown, as ever, but magic to an enderman when it
/// carries Ender's Ender.
pub fn hit_kind(ender: bool, kind: &str) -> &'static str {
    if ender && kind == "minecraft:enderman" {
        "minecraft:indirect_magic"
    } else {
        "minecraft:thrown"
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::shot::shot_full;
    use crate::vec::{V3, v3};

    fn a_shot() -> Shot {
        Shot::new(
            V3::ZERO,
            v3(0.0, 0.0, 1.0),
            0.0,
            v3(0.0, 1.0, 0.0),
            0.0,
            9999,
            0.7,
            1.2,
            0.04,
            V3::ZERO,
            shot_full(0, 0, 1.0, 4.0, 0, 40, 0),
        )
    }

    #[test]
    fn speedy_doubles_then_triples_and_caps() {
        assert_eq!([0, 1, 2, 7].map(|l| Boost::of_levels(true, l, 0).speed), [1.0, 2.0, 3.0, 3.0]);
        assert_eq!([0, 1, 2].map(|l| Boost::of_levels(false, l, 0).speed), [1.0, 2.0, 2.0]);
    }

    #[test]
    fn a_boosted_shot_flies_faster_all_the_way() {
        let plain = a_shot();
        let mut fast = a_shot();
        Boost::of_levels(true, 2, 1).apply(&mut fast);
        assert!((fast.speed() - plain.speed() * 3.0).abs() < 1e-5);
        assert!((fast.limit - plain.limit * 3.0).abs() < 1e-9);
        assert!((fast.first_speed - plain.first_speed * 3.0).abs() < 1e-9);
        assert!(fast.ender && !plain.ender);
        let mut same = a_shot();
        Boost::NONE.apply(&mut same);
        assert_eq!((same.speed(), same.ender), (plain.speed(), false));
    }

    #[test]
    fn scopes_nest_and_end() {
        assert_eq!(current(), Boost::NONE);
        {
            let _outer = set(Boost::of_levels(true, 1, 0));
            {
                let _inner = set(Boost::of_levels(true, 2, 1));
                assert_eq!(current(), Boost::of_levels(true, 2, 1));
            }
            assert_eq!(current(), Boost::of_levels(true, 1, 0));
        }
        assert_eq!(current(), Boost::NONE);
    }

    #[test]
    fn only_enders_ender_hurts_endermen_as_magic() {
        assert_eq!(hit_kind(true, "minecraft:enderman"), "minecraft:indirect_magic");
        assert_eq!(hit_kind(false, "minecraft:enderman"), "minecraft:thrown");
        assert_eq!(hit_kind(true, "minecraft:zombie"), "minecraft:thrown");
    }
}
