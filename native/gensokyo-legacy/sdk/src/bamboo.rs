use mod_api::{
    BlockPart, BlockState, BlockUpdateFlags, Flow, IsBonemealSuccessEvent,
    IsValidBonemealTargetEvent, LevelHost, LevelRandomHost, LevelSide, LevelWriteHost,
    PerformBonemealEvent, RandomSource, RandomTickEvent,
};

pub(crate) const VARIANTS: [(&str, i32); 2] = [
    ("horizon_gensokyo_legacy:bamboo_of_the_lost", 32),
    ("horizon_gensokyo_legacy:bushy_bamboo_of_the_lost", 40),
];

pub(crate) struct LostBamboo(pub(crate) &'static str, pub(crate) i32);

impl LostBamboo {
    fn same(&self, level: &dyn LevelHost, pos: [i32; 3]) -> bool {
        level
            .block_state(pos)
            .and_then(|state| level.state_block(state))
            == Some(self.0)
    }

    fn top(&self, level: &dyn LevelHost, [x, y, z]: [i32; 3]) -> Option<[i32; 3]> {
        let mut top = y;
        while self.same(level, [x, top + 1, z]) {
            top += 1;
            if top - y >= self.1 {
                return None;
            }
        }
        Some([x, top, z])
    }

    fn room(&self, level: &dyn LevelHost, [x, y, z]: [i32; 3], state: BlockState) -> Option<i32> {
        let growing = level.state_with_property(state, "stage", "0")?;
        let up = [x, y + 1, z];
        if state != growing
            || !level.is_loaded(up)
            || !matches!(
                level
                    .block_state(up)
                    .and_then(|state| level.state_block(state)),
                Some("minecraft:air" | "minecraft:cave_air" | "minecraft:void_air")
            )
        {
            return None;
        }
        let mut height = 1;
        while height < self.1 && self.same(level, [x, y - height, z]) {
            height += 1;
        }
        (height < self.1).then_some(height)
    }

    fn grow(&self, level: &mut dyn LevelWriteHost, [x, y, z]: [i32; 3]) -> bool {
        let pos = [x, y, z];
        let Some(state) = level.block_state(pos) else {
            return false;
        };
        let Some(height) = self.room(level, pos, state) else {
            return false;
        };
        let leaves = if height == 1 { "small" } else { "large" };
        let Some(next) = level
            .state_with_property(state, "age", if height >= 2 { "1" } else { "0" })
            .and_then(|state| level.state_with_property(state, "leaves", leaves))
            .and_then(|state| {
                level.state_with_property(
                    state,
                    "stage",
                    if height + 1 == self.1 { "1" } else { "0" },
                )
            })
        else {
            return false;
        };
        if !level.set_block(
            [x, y + 1, z],
            next,
            BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS,
        ) {
            return false;
        }
        if height >= 2 {
            level.set_block_property(pos, "leaves", "small", 2);
        }
        let older = [x, y - 1, z];
        if height > 2 {
            level.set_block_property(older, "leaves", "none", 2);
        }
        true
    }
}

#[mod_api::horizon_part]
impl BlockPart for LostBamboo {
    fn random_tick(&self, level: &mut dyn LevelWriteHost, event: &mut RandomTickEvent) -> Flow {
        let [x, y, z] = [event.pos.x, event.pos.y, event.pos.z];
        if level.raw_brightness([x, y + 1, z], 0) >= 9
            && self
                .room(level, [event.pos.x, event.pos.y, event.pos.z], event.state)
                .is_some()
            && level.with_random(|rng| rng.next_int_bound(3).is_ok_and(|draw| draw < 2))
                == Some(true)
        {
            self.grow(level, [event.pos.x, event.pos.y, event.pos.z]);
        }
        Flow::Cancel
    }

    fn is_valid_bonemeal_target(
        &self,
        level: LevelSide<'_>,
        event: &mut IsValidBonemealTargetEvent,
    ) -> Option<bool> {
        let level: &dyn LevelHost = match level {
            LevelSide::Server(level) => level,
            LevelSide::Client(level) => level,
        };
        Some(
            self.top(level, [event.pos.x, event.pos.y, event.pos.z])
                .and_then(|top| self.room(level, top, level.block_state(top)?))
                .is_some(),
        )
    }

    fn is_bonemeal_success(&self, _: &mut dyn LevelRandomHost, event: &mut IsBonemealSuccessEvent) {
        event.success = true;
    }

    fn perform_bonemeal(&self, level: &mut dyn LevelWriteHost, event: &mut PerformBonemealEvent) {
        if let Some([x, y, z]) = self.top(level, [event.pos.x, event.pos.y, event.pos.z]) {
            let second = level.with_random(|rng| rng.next_boolean()).unwrap_or(false);
            if self.grow(level, [x, y, z]) && second {
                self.grow(level, [x, y + 1, z]);
            }
        }
    }
}
