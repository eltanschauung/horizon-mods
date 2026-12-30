//! A player's heart: the PE flight spends, filling again by itself once it has woken.
//!
//! A heart starts asleep and empty. PE Apples (Kappa Tech) put PE in, but none of it can be spent
//! and nothing fills by itself until the heart has been full once: then it wakes for good. The
//! Doll Charger takes 400 PE from a waking heart that has some, leaving it in debt that never shows
//! (it reads 0), paid back at the same pace whatever the heart.

use crate::roster::{Special, Stats};

/// A Redline heart refills after running dry at half its kind's Redline pace.
pub(crate) const REDLINE_PACE: f32 = 0.5;

/// Seconds a heart (not a Redline one) stays locked after running dry.
pub const LOCKOUT: f32 = 6.0;
/// What the Doll Charger takes.
pub const CHARGER_TOLL: f32 = 400.0;
/// PE a second a heart in debt pays back, whatever its kind: a middling Balanced heart's pace.
pub const DEBT_RATE: f32 = 1.0;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Heart {
    /// Below 0 when in debt.
    pub pe: f32,
    /// Seconds since PE was last spent.
    idle: f32,
    /// Seconds it stays locked, run dry.
    pub locked: f32,
    /// A Redline heart run dry: filling at its kind's Redline pace until full.
    dry: bool,
    /// Whether it has been full once, and so fills by itself and can be spent.
    pub awake: bool,
}

impl Heart {
    /// One kept from before.
    pub fn kept(pe: f32, awake: bool) -> Heart {
        Heart {
            pe,
            awake,
            ..Heart::default()
        }
    }

    /// What it shows: never below 0.
    pub fn shown(&self) -> f32 {
        self.pe.max(0.0)
    }

    /// Whether it is working: awake and not locked out (what unlocks danmaku charging).
    pub fn working(&self) -> bool {
        self.awake && self.locked <= 0.0
    }

    /// Whether it can pay for flight now.
    pub fn usable(&self) -> bool {
        self.awake && self.locked <= 0.0 && self.pe > 0.0
    }

    /// Whether it can pay for something that goes on: not one just run dry, though a Redline one
    /// has a little again at once.
    pub fn carries(&self) -> bool {
        self.usable() && !self.dry
    }

    /// Spends `amount`; false (and nothing spent) while it is asleep or locked. Running dry locks
    /// it, or a Redline heart starts filling at once.
    pub fn spend(&mut self, amount: f32, stats: &Stats) -> bool {
        if !self.awake || self.locked > 0.0 {
            return false;
        }
        self.idle = 0.0;
        self.pe -= amount;
        if self.pe <= 0.0 {
            self.pe = 0.0;
            if stats.special == Special::Redline {
                self.dry = true;
            } else if stats.kind.locks() {
                self.locked = LOCKOUT;
            }
        }
        true
    }

    /// PE put in from outside (a PE Apple): it pays debt first, and a heart filled wakes.
    pub fn gain(&mut self, amount: f32, stats: &Stats) {
        self.pe = (self.pe + amount).min(stats.max);
        if self.pe >= stats.max {
            self.awake = true;
        }
    }

    /// The Doll Charger's toll, when the heart is awake and has PE: whether it was taken.
    pub fn pay_toll(&mut self) -> bool {
        if !self.awake || self.pe <= 0.0 {
            return false;
        }
        self.pe -= CHARGER_TOLL;
        self.idle = 0.0;
        self.locked = 0.0;
        self.dry = false;
        true
    }

    /// `seconds` pass: debt is paid back; an asleep heart waits for PE; a locked one waits;
    /// otherwise it fills, after its wait (at once, and at its kind's Redline pace, when a Redline
    /// heart ran dry).
    pub fn tick(&mut self, seconds: f32, stats: &Stats) {
        if self.pe < 0.0 {
            self.pe = (self.pe + DEBT_RATE * seconds).min(0.0);
            self.idle = 0.0;
            return;
        }
        self.pe = self.pe.min(stats.max);
        if !self.awake {
            if self.pe >= stats.max {
                self.awake = true;
            }
            return;
        }
        if self.locked > 0.0 {
            self.locked = (self.locked - seconds).max(0.0);
            return;
        }
        self.idle += seconds;
        if self.dry {
            self.pe = (self.pe + stats.rate() * stats.kind.redline() * REDLINE_PACE * seconds).min(stats.max);
            if self.pe >= stats.max {
                self.dry = false;
            }
        } else if self.idle >= (stats.kind.wait_seconds() - stats.wait_less).max(0.0) {
            self.pe = (self.pe + stats.rate() * seconds).min(stats.max);
        }
    }
}

/// Meiling's breathing: what the heart gains in a tick of it, over what it gains anyway.
pub const BREATH: f32 = 2.0;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_heart_run_dry_carries_nothing_until_full() {
        let s = stats(Some("lunatic:inubashiri_momiji"));
        let mut h = awake(&s);
        assert!(h.carries());
        h.spend(s.max, &s);
        h.tick(1.0, &s);
        assert!(h.usable() && !h.carries());
    }

    #[test]
    fn breathing_fills_a_heart_three_times_as_fast() {
        let s = stats(Some("lunatic:hong_meiling"));
        let (mut a, mut b) = (awake(&s), awake(&s));
        a.spend(20.0, &s);
        b.spend(20.0, &s);
        for h in [&mut a, &mut b] {
            h.tick(30.0, &s);
            h.pe = 5.0;
        }
        a.tick(1.0, &s);
        b.tick(1.0 + BREATH, &s);
        assert!(((b.pe - 5.0) / (a.pe - 5.0) - 3.0).abs() < 0.01);
    }
    use crate::roster::stats;

    fn awake(s: &Stats) -> Heart {
        Heart::kept(s.max, true)
    }

    fn drain(h: &mut Heart, s: &Stats) {
        while h.usable() {
            h.spend(0.1, s);
        }
    }

    #[test]
    fn an_awake_heart_fills_after_its_wait() {
        let s = stats(Some("lunatic:hakurei_reimu"));
        let mut h = awake(&s);
        assert_eq!(h.pe, 22.0);
        h.spend(10.0, &s);
        h.tick(3.9, &s);
        assert_eq!(h.pe, 12.0, "balanced waits 4 s");
        h.tick(1.0, &s);
        assert!(h.pe > 12.0);
    }

    #[test]
    fn a_new_heart_sleeps_until_filled_once() {
        let s = stats(Some("lunatic:hakurei_reimu"));
        let mut h = Heart::default();
        h.tick(60.0, &s);
        assert_eq!(h.pe, 0.0, "nothing fills by itself");
        h.gain(3.0, &s);
        assert_eq!(h.pe, 3.0);
        assert!(
            !h.usable() && !h.spend(1.0, &s),
            "and what is in it cannot be spent"
        );
        assert!(!h.pay_toll(), "nor taken by the charger");
        for _ in 0..7 {
            h.gain(3.0, &s);
        }
        assert!(h.awake && h.usable() && h.pe == s.max, "full: it wakes");
        h.spend(10.0, &s);
        h.tick(10.0, &s);
        assert!(h.pe > 12.0, "and fills itself from then on");
    }

    #[test]
    fn the_charger_leaves_a_debt_that_never_shows() {
        for who in [
            "lunatic:hakurei_reimu",
            "lunatic:patchouli_knowledge",
            "lunatic:cirno",
        ] {
            let s = stats(Some(who));
            let mut h = awake(&s);
            h.spend(s.max - 5.0, &s);
            assert!(h.pay_toll());
            assert_eq!(h.pe, -395.0);
            assert_eq!(h.shown(), 0.0);
            assert!(!h.usable() && !h.pay_toll(), "nothing more to take");
            h.tick(394.0, &s);
            assert!(
                (h.pe + 1.0).abs() < 1e-2,
                "{who}: paid back at the same pace: {}",
                h.pe
            );
            h.tick(1.0, &s);
            assert_eq!(h.pe, 0.0);
            h.tick(s.kind.wait_seconds() + 1.0, &s);
            assert!(h.pe > 0.0, "{who}: then it fills as usual");
        }
    }

    #[test]
    fn a_plain_heart_locks_when_dry() {
        let s = stats(Some("lunatic:hakurei_reimu"));
        let mut h = awake(&s);
        drain(&mut h, &s);
        assert!(h.locked > 0.0 && !h.usable());
        assert!(!h.spend(1.0, &s));
        h.tick(LOCKOUT, &s);
        assert_eq!(h.locked, 0.0);
        assert_eq!(h.pe, 0.0, "then it waits as usual");
    }

    #[test]
    fn a_redline_heart_refills_at_once_at_its_kinds_pace() {
        let s = stats(Some("lunatic:inubashiri_momiji"));
        let mut h = awake(&s);
        drain(&mut h, &s);
        assert_eq!(h.locked, 0.0, "no lockout");
        h.tick(1.0, &s);
        assert!(
            (h.pe - s.rate() * REDLINE_PACE).abs() < 1e-3,
            "a Balanced heart: half its usual pace"
        );
        let s = stats(Some("lunatic:hong_meiling"));
        let mut h = awake(&s);
        drain(&mut h, &s);
        h.tick(1.0, &s);
        assert!(
            (h.pe - s.rate() * 2.5 * REDLINE_PACE).abs() < 1e-3,
            "a Capacity heart: far faster"
        );
        h.tick(120.0, &s);
        assert_eq!(h.pe, s.max);
        let s = stats(Some("lunatic:inubashiri_momiji"));
        h.tick(10.0, &s);
        assert_eq!(h.pe, s.max);
    }

    #[test]
    fn a_fairys_heart_shrugs_off_running_dry() {
        let s = stats(Some("lunatic:cirno"));
        let mut h = awake(&s);
        drain(&mut h, &s);
        assert_eq!(h.locked, 0.0, "no lockout");
        h.tick(1.0, &s);
        assert_eq!(h.pe, 0.0, "and no hurry: it waits as ever");
        h.tick(1.0, &s);
        assert!(
            (h.pe - s.rate()).abs() < 1e-3,
            "then fills at its usual pace"
        );
    }

    #[test]
    fn flight_is_short() {
        let s = stats(Some("lunatic:hakurei_reimu"));
        let mut h = awake(&s);
        let mut ticks = 0;
        while h.usable() {
            h.spend(crate::FLY_PE / 20.0, &s);
            ticks += 1;
        }
        assert!(
            (200..=240).contains(&ticks),
            "about 11 seconds aloft: {ticks}"
        );
    }
}
