use mod_api::{EntityRef, Host, LevelRef};

use super::{Foe, MobFrame};
use crate::spatial::{Grid, swept};
use crate::vec::V3;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Hostility {
    NaturalEnemy,
    DecoyOnly,
}

/// Read the target the vanilla AI actually acquired. A cursed decoy can lure
/// monsters on purpose, but its target must not create general THMobs aggro.
pub(super) fn targeting_thmobs(host: &dyn Host, entity: EntityRef) -> bool {
    host.mob(entity)
        .and_then(|mob| mob.target(host))
        .and_then(|target| target.entity().kind(host))
        .is_some_and(|kind| crate::mobs::by_kind(&kind.id(host))
            .is_some_and(|mob| mob.id != "cursed_decoy_doll"))
}

#[derive(Default)]
pub(super) struct Monsters {
    grid: Grid,
    positions: Vec<(u32, V3)>,
}

impl Monsters {
    pub(super) fn snapshot(host: &dyn Host, tracked: &[(u32, Hostility)]) -> Self {
        let mut monsters = Self::default();
        for &(id, hostility) in tracked {
            if hostility != Hostility::NaturalEnemy {
                continue;
            }
            let Some(entity) = host.entity(id) else { continue };
            if !targeting_thmobs(host, entity) {
                continue;
            }
            if let Some(pos) = entity.position(host) {
                monsters.grid.insert([pos; 2]);
                monsters.positions.push((id, V3::from_array(pos)));
            }
        }
        monsters
    }

    pub(super) fn closest(
        &self,
        host: &dyn Host,
        level: LevelRef,
        mob: &MobFrame,
        radius: f64,
        scratch: &mut Vec<usize>,
    ) -> Option<u32> {
        let at = mob.position.array();
        let eye = [at[0], mob.eye_y(), at[2]];
        let mut best = None;
        let mut distance = radius;
        for &index in self.grid.query(swept(at, at, radius), scratch) {
            let (id, pos) = self.positions[index];
            let away = (pos - mob.position).length();
            if away >= distance {
                continue;
            }
            let Some(foe) = Foe::mob(host, level, mob.position, id, radius) else {
                continue;
            };
            if level.line_of_sight(host, eye, [foe.at.x, foe.eye, foe.at.z]) == Some(true) {
                best = Some(id);
                distance = away;
            }
        }
        best
    }
}

#[cfg(test)]
mod tests {
    use super::super::hostility;
    use super::Hostility;

    #[test]
    fn ordinary_monsters_only_qualify_for_the_decoy() {
        for kind in ["skeleton", "spider", "blaze", "piglin_brute", "hoglin", "witch"] {
            assert_eq!(hostility(&format!("minecraft:{kind}")), Some(Hostility::DecoyOnly));
        }
        for kind in ["creeper", "cow", "wolf", "iron_golem", "enderman", "piglin"] {
            assert_eq!(hostility(&format!("minecraft:{kind}")), None);
        }
        assert_eq!(hostility("thmobs:fairy"), None);
    }

    #[test]
    fn vanilla_threats_are_eligible_for_reciprocal_targeting() {
        for kind in [
            "zombie", "husk", "zombie_villager", "drowned", "pillager", "vindicator",
            "evoker", "illusioner", "ravager", "vex", "zoglin", "wither", "warden",
        ] {
            assert_eq!(hostility(&format!("minecraft:{kind}")), Some(Hostility::NaturalEnemy));
        }
    }
}
