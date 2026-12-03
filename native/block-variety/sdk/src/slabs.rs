use mod_api::{
    BlockPart, BlockState, BlockUpdateFlags, Flow, LevelHost, LevelWriteHost, RandomSource,
    RandomTickEvent, Registrar,
};

pub const GRASS: &str = "block_variety:grass_slab";
const DIRT: &str = "block_variety:dirt_slab";
const VANILLA_GRASS: &str = "minecraft:grass_block";
const VANILLA_DIRT: &str = "minecraft:dirt";

pub fn register(registrar: &mut dyn Registrar) {
    for (name, grassy) in [(DIRT, false), (GRASS, true)] {
        let block = registrar.block_key(name);
        registrar.block_part(block, SoilSlab { grassy });
    }
}

struct SoilSlab {
    grassy: bool,
}

#[mod_api::horizon_part]
impl BlockPart for SoilSlab {
    fn random_tick(&self, level: &mut dyn LevelWriteHost, event: &mut RandomTickEvent) -> Flow {
        let pos = [event.pos.x, event.pos.y, event.pos.z];
        if !has_light(level, pos, event.state, 4) {
            if self.grassy
                && let Some(dirt) = change_slab(level, event.state, DIRT)
            {
                level.set_block(
                    pos,
                    dirt,
                    BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS,
                );
            }
            return Flow::Cancel;
        }
        if !has_light(level, pos, event.state, 9) {
            return Flow::Cancel;
        }

        // A vanilla grass block can only replace full dirt. Let each dirt slab
        // sample the inverse of its spread offsets so vanilla grass can seed it.
        let Some(offsets) = level.with_random(|random| -> [[i32; 3]; 4] {
            std::array::from_fn(|_| {
                [
                    random.next_int_bound(3).unwrap() - 1,
                    random.next_int_bound(5).unwrap() - 3,
                    random.next_int_bound(3).unwrap() - 1,
                ]
            })
        }) else {
            return Flow::Cancel;
        };

        if self.grassy {
            for offset in offsets {
                let target = std::array::from_fn(|axis| pos[axis] + offset[axis]);
                spread_to(level, target);
            }
        } else {
            let grows = offsets.into_iter().any(|offset| {
                let source = std::array::from_fn(|axis| pos[axis] - offset[axis]);
                level.is_loaded(source)
                    && level.block_state(source).is_some_and(|state| {
                        level.state_block(state) == Some(VANILLA_GRASS)
                            && has_light(level, source, state, 9)
                    })
            });
            if grows && let Some(grass) = change_slab(level, event.state, GRASS) {
                level.set_block(
                    pos,
                    grass,
                    BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS,
                );
            }
        }
        Flow::Cancel
    }
}

fn has_light(level: &dyn LevelHost, pos: [i32; 3], state: BlockState, minimum: i32) -> bool {
    let above = [pos[0], pos[1] + 1, pos[2]];
    !level
        .state_fluid_state(state)
        .is_some_and(|fluid| !fluid.is_empty())
        && !level
            .fluid_state(above)
            .is_some_and(|fluid| !fluid.is_empty())
        && level.raw_brightness(above, 0) >= minimum
}

fn spread_to(level: &mut dyn LevelWriteHost, pos: [i32; 3]) {
    if !level.is_loaded(pos) {
        return;
    }
    let Some(state) = level.block_state(pos) else {
        return;
    };
    let destination = match level.state_block(state) {
        Some(DIRT) => change_slab(level, state, GRASS),
        Some(VANILLA_DIRT) => {
            let above = [pos[0], pos[1] + 1, pos[2]];
            let snowy = level
                .block_state(above)
                .and_then(|state| level.state_block(state))
                .is_some_and(|block| matches!(block, "minecraft:snow" | "minecraft:snow_block"));
            level.block_state_id(if snowy {
                "minecraft:grass_block[snowy=true]"
            } else {
                VANILLA_GRASS
            })
        }
        _ => None,
    };
    if let Some(destination) = destination
        && has_light(level, pos, state, 9)
    {
        level.set_block(
            pos,
            destination,
            BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS,
        );
    }
}

fn change_slab(level: &dyn LevelHost, from: BlockState, name: &str) -> Option<BlockState> {
    let kind = ["bottom", "top", "double"]
        .into_iter()
        .find(|kind| level.state_with_property(from, "type", kind) == Some(from))?;
    let wet = level.state_with_property(from, "waterlogged", "true") == Some(from);
    let to = level.block_state_id(name)?;
    let to = level.state_with_property(to, "type", kind)?;
    level.state_with_property(to, "waterlogged", if wet { "true" } else { "false" })
}
