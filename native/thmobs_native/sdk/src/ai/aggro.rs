pub(super) const LEASH: f64 = 16.0;
const UNSEEN_LIMIT: u16 = 60;
const RETALIATION_UNSEEN_LIMIT: u16 = 300;

#[derive(Clone, Copy, Debug)]
struct Target {
    id: u32,
    retaliation: bool,
    unseen: u16,
}

#[derive(Clone, Debug, Default)]
pub(super) struct Aggro {
    target: Option<Target>,
    // Pack and familiar alerts cannot immediately reacquire an unseen target.
    last_lost: Option<u32>,
}

impl Aggro {
    pub(super) fn id(&self) -> Option<u32> {
        self.target.map(|target| target.id)
    }

    pub(super) fn retaliation(&self) -> bool {
        self.target.is_some_and(|target| target.retaliation)
    }

    pub(super) fn engage(&mut self, id: u32, retaliation: bool) {
        if let Some(target) = &mut self.target
            && target.id == id
        {
            target.retaliation |= retaliation;
            return;
        }
        self.target = Some(Target {
            id,
            retaliation,
            unseen: 0,
        });
    }

    pub(super) fn permits_alert(&self, id: u32) -> bool {
        self.last_lost != Some(id)
    }

    pub(super) fn observe(&mut self, sees: bool) -> bool {
        let Some(target) = &mut self.target else {
            return false;
        };
        if sees {
            target.unseen = 0;
            if self.last_lost == Some(target.id) {
                self.last_lost = None;
            }
        } else {
            target.unseen += 1;
            let limit = if target.retaliation {
                RETALIATION_UNSEEN_LIMIT
            } else {
                UNSEEN_LIMIT
            };
            if target.unseen >= limit {
                self.disengage();
                return false;
            }
        }
        true
    }

    pub(super) fn disengage(&mut self) {
        if let Some(target) = self.target.take() {
            self.last_lost = Some(target.id);
        }
    }

    pub(super) fn clear(&mut self) {
        self.target = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_visible_tick_resets_the_consecutive_loss_timer() {
        let mut aggro = Aggro::default();
        aggro.engage(1, false);
        for _ in 0..59 {
            assert!(aggro.observe(false));
        }
        assert!(aggro.observe(true));
        for _ in 0..59 {
            assert!(aggro.observe(false));
        }
        assert!(!aggro.observe(false));
        assert_eq!(aggro.id(), None);
        assert!(!aggro.permits_alert(1));
    }

    #[test]
    fn retaliation_keeps_the_exact_target_for_300_unseen_ticks() {
        let mut aggro = Aggro::default();
        aggro.engage(1, true);
        for _ in 0..299 {
            // Repeated alerts on the same target must preserve both the timer and retaliation.
            aggro.engage(1, false);
            assert!(aggro.observe(false));
        }
        assert!(!aggro.observe(false));
        assert_eq!(aggro.id(), None);
    }

    #[test]
    fn disengagement_clears_a_retaliation_target_too() {
        let mut aggro = Aggro::default();
        aggro.engage(1, true);
        aggro.disengage();
        assert_eq!(aggro.id(), None);
        assert!(!aggro.retaliation());
        assert!(!aggro.permits_alert(1));
    }

    #[test]
    fn changing_target_does_not_inherit_its_predecessors_timer() {
        let mut aggro = Aggro::default();
        aggro.engage(1, false);
        for _ in 0..59 {
            assert!(aggro.observe(false));
        }
        aggro.engage(2, false);
        assert!(aggro.observe(false));
        assert_eq!(aggro.id(), Some(2));
    }
}
