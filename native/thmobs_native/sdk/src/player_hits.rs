use std::{cell::Cell, collections::HashMap, sync::{LazyLock, Mutex}, time::{Duration, Instant}};

use mod_api::{Flow, LivingKnockbackEvent, ServerHost};

const PROJECTILE_DAMAGE: &str = "minecraft:mob_projectile";
const IMMUNITY: Duration = Duration::from_secs(2);

static IMMUNE_UNTIL: LazyLock<Mutex<HashMap<i32, Instant>>> = LazyLock::new(Default::default);

// Marks a player's synchronous danmaku hit without tagging other mods' projectiles.
thread_local! {
    static PROJECTILE_HIT: Cell<Option<(i32, i32)>> = const { Cell::new(None) };
}

struct ProjectileHitScope(Option<(i32, i32)>);

impl Drop for ProjectileHitScope {
    fn drop(&mut self) {
        PROJECTILE_HIT.set(self.0);
    }
}

/// How much of armour the danmaku of the mobs that come on their own ignores, as Breach does.
const PIERCES: f32 = 0.1;

/// `damage` made more by what armour would have kept of it beyond the rest.
fn pierced(damage: f32, armor: f32, toughness: f32) -> f32 {
    let kept = (armor - 4.0 * damage / (toughness + 8.0)).clamp(armor.min(100.0) * 0.2, 20.0) / 25.0;
    damage * (1.0 - kept * (1.0 - PIERCES)) / (1.0 - kept)
}

/// `pierces`: its shot goes through some of the armour ([`PIERCES`]).
pub(crate) fn hurt(host: &mut dyn ServerHost, id: u32, damage: f32, owner: u32, player: bool, pierces: bool) {
    let Some(victim) = host.entity(id) else {
        return;
    };
    let damage = match host.living(victim).filter(|_| pierces) {
        Some(l) => {
            let value = |id| l.attribute_value(host, id).unwrap_or(0.0).max(0.0) as f32;
            pierced(damage, value("minecraft:armor"), value("minecraft:armor_toughness"))
        }
        None => damage,
    };
    let causing = host.entity(owner);
    let _scope = player.then(|| {
        ProjectileHitScope(PROJECTILE_HIT.replace(Some((
            id as i32,
            causing.map_or(0, |entity| entity.id() as i32),
        ))))
    });
    victim.hurt(host, PROJECTILE_DAMAGE, damage, causing, causing);
}

pub(crate) fn knockback(event: &LivingKnockbackEvent<'_>) -> Flow {
    if event.kind != "minecraft:player" {
        return Flow::Continue;
    }
    if IMMUNE_UNTIL.lock().is_ok_and(|immune| {
        immune.get(&event.entity).is_some_and(|&until| Instant::now() < until)
    }) {
        Flow::Cancel
    } else {
        Flow::Continue
    }
}

pub fn confirm_knockback(victim: i32, causing: i32, damage_type: &str) {
    if damage_type != PROJECTILE_DAMAGE || PROJECTILE_HIT.get() != Some((victim, causing)) {
        return;
    }
    if let Ok(mut immune) = IMMUNE_UNTIL.lock() {
        let now = Instant::now();
        immune.retain(|_, until| now < *until);
        immune.entry(victim).or_insert(now + IMMUNITY);
    }
}

pub(crate) fn clear() {
    if let Ok(mut immune) = IMMUNE_UNTIL.lock() {
        immune.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tenth_of_armour_is_ignored() {
        assert_eq!(pierced(8.0, 0.0, 0.0), 8.0);
        // Armour keeping 16 of 25 keeps nine tenths of that: 0.36 of it goes through, and 0.424 now.
        assert!((pierced(8.0, 20.0, 0.0) - 8.0 * 0.424 / 0.36).abs() < 0.001);
        assert!(pierced(8.0, 1000.0, 20.0).is_finite());
    }
}
