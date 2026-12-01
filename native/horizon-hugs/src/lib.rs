use std::{
    collections::HashMap,
    sync::{LazyLock, Mutex},
    time::{Duration, Instant},
};

use mod_api::Hooks;

#[derive(Default)]
struct Hugs;

#[mod_api::horizon_mod]
impl Hooks for Hugs {}

#[derive(Default)]
struct Cooldowns {
    hug: HashMap<u128, Instant>,
    regeneration: HashMap<u128, Instant>,
}

#[derive(PartialEq, Eq, Debug)]
pub enum Hug {
    CoolingDown,
    Accepted { regenerate: bool },
}

impl Cooldowns {
    fn hug(&mut self, sender: u128, recipient: u128, now: Instant) -> Hug {
        self.hug.retain(|_, expiry| *expiry > now);
        if self.hug.contains_key(&sender) {
            return Hug::CoolingDown;
        }
        self.hug.insert(sender, now + Duration::from_secs(5));

        self.regeneration.retain(|_, expiry| *expiry > now);
        let regenerate =
            !self.regeneration.contains_key(&sender) && !self.regeneration.contains_key(&recipient);
        if regenerate {
            let expiry = now + Duration::from_secs(120);
            self.regeneration.insert(sender, expiry);
            self.regeneration.insert(recipient, expiry);
        }
        Hug::Accepted { regenerate }
    }
}

pub fn hug(sender: u128, recipient: u128) -> Hug {
    static COOLDOWNS: LazyLock<Mutex<Cooldowns>> = LazyLock::new(Mutex::default);
    COOLDOWNS
        .lock()
        .expect("hug cooldown lock poisoned")
        .hug(sender, recipient, Instant::now())
}

pub fn within_hug_range(a: [f64; 3], b: [f64; 3]) -> bool {
    a.into_iter()
        .zip(b)
        .map(|(a, b)| (a - b).powi(2))
        .sum::<f64>()
        <= 9.0
}
