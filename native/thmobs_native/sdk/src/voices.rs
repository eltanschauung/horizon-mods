use std::{collections::HashSet, sync::{LazyLock, Mutex}};

use mod_api::{EntityRef, LevelRef, ServerHost, SoundSource};

use crate::{mobs::Mob, vec::Rng};

#[derive(Clone, Copy)]
struct Sound(&'static str, f32, f32);

impl Sound {
    fn play(self, host: &mut dyn ServerHost, level: LevelRef, at: [f64; 3]) {
        level.play_sound(host, self.0, at, SoundSource::Master, self.1, self.2);
    }
}

struct Voice {
    idle: Sound,
    hurt: Sound,
    death: Sound,
}

static PHANTOM: Voice = Voice {
    idle: Sound("minecraft:entity.vex.ambient", 2.0, 0.85),
    hurt: Sound("minecraft:entity.vex.hurt", 2.0, 0.95),
    death: Sound("minecraft:entity.vex.death", 2.0, 0.95),
};

static FAIRY: Voice = Voice {
    idle: Sound("minecraft:entity.allay.ambient_with_item", 0.65, 1.25),
    hurt: Sound("minecraft:entity.allay.hurt", 1.0, 1.2),
    death: Sound("minecraft:entity.allay.death", 0.75, 1.10),
};

static HURT: LazyLock<Mutex<HashSet<u32>>> = LazyLock::new(Default::default);

fn voice(spec: &Mob) -> Option<&'static Voice> {
    if spec.id == "phantom" {
        Some(&PHANTOM)
    } else {
        crate::flower_spawn::is_fairy(spec).then_some(&FAIRY)
    }
}

pub(crate) fn hit(id: u32, spec: &Mob) {
    if voice(spec).is_some() && let Ok(mut hurt) = HURT.lock() {
        hurt.insert(id);
    }
}

fn take_hit(id: u32) -> bool {
    HURT.lock().is_ok_and(|mut hurt| hurt.remove(&id))
}

pub(crate) fn forget(id: u32) {
    take_hit(id);
}

pub(crate) fn tick(host: &mut dyn ServerHost, level: LevelRef, entity: EntityRef, spec: &Mob, at: [f64; 3], age: i64, idle: bool) {
    let Some(voice) = voice(spec) else { return };
    if take_hit(entity.id()) {
        voice.hurt.play(host, level, at);
    } else if idle && (age + i64::from(entity.id()) * 47) % (75 + i64::from(entity.id() % 71)) == 0 {
        voice.idle.play(host, level, at);
    }
}

pub(crate) fn death(host: &mut dyn ServerHost, id: u32, spec: &Mob) {
    let Some(voice) = voice(spec) else { return };
    let Some(entity) = host.entity(id) else { return };
    if let (Some(level), Some(at)) = (entity.level(host), entity.position(host)) {
        voice.death.play(host, level, at);
    }
}

pub(crate) fn phantom_attack(host: &mut dyn ServerHost, level: LevelRef, id: u32, age: i64, at: [f64; 3]) {
    let seed = (age as u64).wrapping_mul(0x2545_F491_4F6C_DD1D) ^ u64::from(id);
    if Rng::new(seed).int(2) == 0 {
        Sound("minecraft:entity.vex.charge", 1.0, 0.95).play(host, level, at);
    }
}
