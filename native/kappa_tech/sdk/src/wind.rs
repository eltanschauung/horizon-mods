//! The Wind Generator's look: Mekanism Generators' wind generator (MIT), its tower, head and three
//! blades built as Mekanism's `ModelWindGenerator` builds them, over its texture recoloured to the
//! Kappa's colours (`art/generators.py`). Its block entity draws it as Mekanism's renderer does,
//! about four and a half blocks tall, facing the way it was set down, its blades turning faster
//! the higher it stands. What it makes is in `machines.rs` (`wind_tick`).

use std::sync::{LazyLock, Mutex};

use mod_api::{
    BlockEntityPart, BlockEntityRenderBoundingBoxEvent, BlockEntitySubmitEvent, BlockPart, ClientHost,
    CubeListBuilder, LayerDefinition, LevelRef, MeshDefinition, ModelPart, PartPose, ServerHost,
};

use crate::machines::WIND_CLEARANCE;

/// The texture: `assets/kappa_tech/textures/entity/wind_generator.png`, 256 x 256.
pub const SPRITE: &str = "kappa_tech:entity/wind_generator";

/// Mekanism's parts: name, texture offset, box origin and size, and pose (offset, then rotation in
/// radians), in texels with +y down.
#[rustfmt::skip]
const PARTS: &[(&str, [i32; 2], [f32; 3], [f32; 3], [f32; 3], [f32; 3])] = &[
    ("head", [20, 0], [-3.5, -3.5, 0.0], [7.0, 7.0, 9.0], [0.0, -48.0, -4.0], [0.0, 0.0, 0.0]),
    ("plateConnector2", [42, 34], [0.0, 0.0, 0.0], [6.0, 6.0, 10.0], [-3.0, 13.0, -7.0], [0.0, 0.0, 0.0]),
    ("plateConnector", [0, 75], [0.0, 0.0, 0.0], [4.0, 2.0, 2.0], [-2.0, 19.0, -5.5], [0.0, 0.0, 0.0]),
    ("plate", [42, 25], [0.0, 0.0, 0.0], [8.0, 8.0, 1.0], [-4.0, 12.0, -8.0], [0.0, 0.0, 0.0]),
    ("bladeCap", [22, 0], [-1.0, -1.0, -8.0], [2.0, 2.0, 1.0], [0.0, -48.0, 0.0], [0.0, 0.0, 0.0]),
    ("bladeCenter", [20, 25], [-2.0, -2.0, -7.0], [4.0, 4.0, 3.0], [0.0, -48.0, 0.0], [0.0, 0.0, 0.0]),
    ("baseRim", [26, 50], [0.0, 0.0, 0.0], [12.0, 2.0, 12.0], [-6.0, 21.0, -6.0], [0.0, 0.0, 0.0]),
    ("base", [10, 64], [0.0, 0.0, 0.0], [16.0, 2.0, 16.0], [-8.0, 22.0, -8.0], [0.0, 0.0, 0.0]),
    ("wire", [74, 0], [-1.0, 0.0, -1.1], [2.0, 65.0, 2.0], [0.0, -46.0, -1.5], [-0.0349066, 0.0, 0.0]),
    ("rearPlate1", [20, 16], [-2.5, -6.0, 0.0], [5.0, 6.0, 3.0], [0.0, -44.5, 4.0], [0.122173, 0.0, 0.0]),
    ("rearPlate2", [36, 16], [-1.5, -5.0, -1.0], [3.0, 5.0, 2.0], [0.0, -45.0, 7.0], [0.2094395, 0.0, 0.0]),
    ("blade1a", [20, 32], [-1.0, -32.0, 0.0], [2.0, 32.0, 1.0], [0.0, -48.0, -5.99], [0.0, 0.0, 0.0]),
    ("blade2a", [20, 32], [-1.0, 0.0, 0.0], [2.0, 32.0, 1.0], [0.0, -48.0, -6.0], [0.0, 0.0, 1.047198]),
    ("blade3a", [20, 32], [-1.0, 0.0, 0.0], [2.0, 32.0, 1.0], [0.0, -48.0, -6.0], [0.0, 0.0, -1.047198]),
    ("blade1b", [26, 32], [-2.0, -28.0, 0.0], [2.0, 28.0, 1.0], [0.0, -48.0, -6.0], [0.0, 0.0, 0.0349066]),
    ("blade2b", [26, 32], [0.0, 0.0, 0.0], [2.0, 28.0, 1.0], [0.0, -48.0, -6.01], [0.0, 0.0, 1.082104]),
    ("blade3b", [26, 32], [0.0, 0.0, 0.0], [2.0, 28.0, 1.0], [0.0, -48.0, -6.01], [0.0, 0.0, -1.012291]),
    ("post1a", [0, 0], [-2.5, 0.0, -2.5], [5.0, 68.0, 5.0], [0.0, -46.0, 0.0], [-0.0349066, 0.0, 0.0349066]),
    ("post1b", [0, 0], [-2.5, 0.0, -2.5], [5.0, 68.0, 5.0], [0.0, -46.0, 0.0], [0.0349066, 0.0, -0.0349066]),
    ("post1c", [0, 0], [-2.5, 0.0, -2.5], [5.0, 68.0, 5.0], [0.0, -46.0, 0.0], [0.0347321, 0.0, 0.0347321]),
    ("post1d", [0, 0], [-2.5, 0.0, -2.5], [5.0, 68.0, 5.0], [0.0, -46.0, 0.0], [-0.0347321, 0.0, -0.0347321]),
];

/// The blades that turn, and the angle each is set at past the turn (Mekanism's: the "b" blades a
/// little past their "a").
const BLADES: [(&str, f32, f32); 6] = [
    ("blade1a", 0.0, 0.0),
    ("blade1b", 0.0, 0.034_906_6),
    ("blade2a", -60.0, 0.0),
    ("blade2b", -60.0, 0.034_906_6),
    ("blade3a", 60.0, 0.0),
    ("blade3b", 60.0, 0.034_906_6),
];

/// The model, baked once.
pub fn mesh() -> MeshDefinition {
    let mut mesh = MeshDefinition::new();
    let root = mesh.root();
    for (name, [u, v], origin, size, [x, y, z], [xr, yr, zr]) in PARTS {
        let cubes = CubeListBuilder::create().tex_offs(*u, *v).add_box(*origin, *size);
        mesh.add_or_replace_child(root, name, cubes, PartPose::offset_and_rotation(*x, *y, *z, *xr, *yr, *zr));
    }
    mesh
}

static MODEL: LazyLock<Mutex<ModelPart>> = LazyLock::new(|| Mutex::new(LayerDefinition::create(mesh(), 256, 256).bake_root()));

/// How far the blades have turned at `time` (in ticks) for a generator at height `y`, in degrees:
/// faster the higher it stands.
pub fn blade_angle(time: f32, y: i32) -> f32 {
    let speed = ((y as f32 + 4.0) / 16.0).clamp(1.0, 18.0);
    (time * speed) % 360.0
}

/// The turn about y for a generator facing `facing`, as Mekanism's renderer turns it.
pub fn facing_degrees(facing: &str) -> f32 {
    match facing {
        "south" => 180.0,
        "west" => 90.0,
        "east" => 270.0,
        _ => 0.0,
    }
}

/// Whether the blocks above the generator at `pos` are open air for its tower and blades.
pub fn clear(host: &dyn ServerHost, level: LevelRef, pos: [i32; 3]) -> bool {
    (1..=WIND_CLEARANCE).all(|dy| {
        matches!(
            crate::block_at(host, level, [pos[0], pos[1] + dy, pos[2]]).as_deref(),
            Some("minecraft:air" | "minecraft:cave_air" | "minecraft:void_air")
        )
    })
}

pub struct WindPart;

#[mod_api::horizon_part]
impl BlockPart for WindPart {}

#[mod_api::horizon_part]
impl BlockEntityPart for WindPart {
    fn block_entity_submit(&self, host: &dyn ClientHost, event: &mut BlockEntitySubmitEvent<'_>) {
        let Ok(mut model) = MODEL.lock() else { return };
        let facing = host
            .block_state_string(event.state)
            .and_then(|s| s.split("facing=").nth(1).map(|f| f.split([',', ']']).next().unwrap_or_default().to_owned()))
            .unwrap_or_default();
        let draw = &mut *event.draw;
        let angle = blade_angle(draw.game_time() as f32 + draw.partial(), event.pos[1]);
        for (name, offset, tilt) in BLADES {
            if let Some(part) = model.get_child_mut(name) {
                part.set_rotation(0.0, 0.0, ((angle + offset) % 360.0).to_radians() + tilt);
            }
        }
        for name in ["bladeCap", "bladeCenter"] {
            if let Some(part) = model.get_child_mut(name) {
                part.set_rotation(0.0, 0.0, angle.to_radians());
            }
        }
        draw.push();
        draw.translate([0.5, 1.5, 0.5]);
        draw.rotate_about([0.0, 1.0, 0.0], facing_degrees(&facing), [0.0, 0.0, 0.0]);
        draw.rotate_about([0.0, 0.0, 1.0], 180.0, [0.0, 0.0, 0.0]);
        draw.model_part(&model, SPRITE, 0xFF_FFFF);
        draw.pop();
    }

    /// The tower and blades reach far past the block: about six and a half blocks up and two and
    /// a half out.
    fn block_entity_render_bounding_box(&self, _: &dyn ClientHost, event: &mut BlockEntityRenderBoundingBoxEvent<'_>) {
        *event.bounds = [-2.5, -0.5, -2.5, 3.5, 7.0, 3.5];
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_model_has_mekanisms_parts() {
        let model = LayerDefinition::create(mesh(), 256, 256).bake_root();
        assert_eq!(model.children().count(), 21);
        for (name, ..) in BLADES {
            assert!(model.get_child(name).is_some(), "{name}");
        }
        // Base on the ground, the blades' tips about 6.5 blocks up (1.5 down from 80 texels).
        let top = PARTS.iter().map(|(_, _, o, _, p, _)| p[1] + o[1]).fold(f32::MAX, f32::min);
        assert_eq!(1.5 - top / 16.0, 6.5);
    }

    #[test]
    fn the_blades_turn_faster_up_high() {
        assert_eq!(blade_angle(0.0, 64), 0.0);
        assert!(blade_angle(10.0, 200) > blade_angle(10.0, 64));
        assert!((0.0..360.0).contains(&blade_angle(123_456.0, 300)));
        assert_eq!(facing_degrees("north"), 0.0);
        assert_eq!(facing_degrees("east"), 270.0);
    }
}
