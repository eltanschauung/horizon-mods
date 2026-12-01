use std::{cell::Cell, collections::HashMap};

use mod_api::ServerHost;

const PROJECTILE_DAMAGE: &str = "minecraft:mob_projectile";
const WINDOW_TICKS: i64 = 20;
const DAMAGE_MULTIPLIERS: [f32; 3] = [1.0, 0.67, 0.34];

#[derive(Default)]
pub(crate) struct Streaks(HashMap<u128, [Option<i64>; 2]>);

fn recent(hit: i64, now: i64) -> bool {
    (0..WINDOW_TICKS).contains(&now.saturating_sub(hit))
}

impl Streaks {
    pub(crate) fn expire(&mut self, now: i64) {
        self.0
            .retain(|_, hits| hits[0].is_some_and(|hit| recent(hit, now)));
    }

    pub(crate) fn hurt(
        &mut self,
        host: &mut dyn ServerHost,
        id: u32,
        damage: f32,
        owner: u32,
        player: Option<(u128, i64)>,
    ) {
        let Some(victim) = host.entity(id) else {
            return;
        };
        let causing = host.entity(owner);
        let Some((uuid, now)) = player else {
            victim.hurt(host, PROJECTILE_DAMAGE, damage, None, causing);
            return;
        };

        let hits = self.0.entry(uuid).or_default();
        let count = hits
            .iter()
            .flatten()
            .filter(|&&hit| recent(hit, now))
            .count();
        let _scope =
            ProjectileHitScope::enter(id as i32, causing.map_or(0, |entity| entity.id() as i32));
        let reduced = damage * DAMAGE_MULTIPLIERS[count];
        if victim.hurt(host, PROJECTILE_DAMAGE, reduced, None, causing) == Some(true) {
            *hits = [Some(now), hits[0]];
        }
    }
}

// Like Lunatic's projectile cooldown guard, this applies only during the
// synchronous hit and restores the outer policy if damage hooks are reentrant.
thread_local! {
    static PROJECTILE_HIT: Cell<Option<(i32, i32)>> = const { Cell::new(None) };
}

struct ProjectileHitScope(Option<(i32, i32)>);

impl ProjectileHitScope {
    fn enter(victim: i32, causing: i32) -> Self {
        Self(PROJECTILE_HIT.replace(Some((victim, causing))))
    }
}

impl Drop for ProjectileHitScope {
    fn drop(&mut self) {
        PROJECTILE_HIT.set(self.0);
    }
}

pub(crate) fn is_projectile_hit(victim: i32, causing: i32, damage_type: &str) -> bool {
    damage_type == PROJECTILE_DAMAGE && PROJECTILE_HIT.get() == Some((victim, causing))
}
