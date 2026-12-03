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

pub(crate) fn hurt(host: &mut dyn ServerHost, id: u32, damage: f32, owner: u32, player: bool) {
    let Some(victim) = host.entity(id) else {
        return;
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
