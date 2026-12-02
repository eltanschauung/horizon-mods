use mod_api::{Host, LevelRef};

use super::{Foe, MobFrame};
use crate::spatial::{Grid, swept};
use crate::vec::V3;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Hostility {
    Monster,
    Creeper,
    Conditional,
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
            let Some(entity) = host.entity(id) else {
                continue;
            };
            if hostility == Hostility::Conditional
                && !host
                    .mob(entity)
                    .and_then(|mob| mob.target(host))
                    .and_then(|target| target.entity().kind(host))
                    .is_some_and(|kind| kind.id(host) == "minecraft:player")
            {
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
