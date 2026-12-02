//! Bamboo Forest of the Lost terrain and canopy. All fields use world coordinates
//! so that each chunk can paint its own columns in any generation order.
use super::{GeneratorData, GeneratorError, ProtoChunk};
use crate::{heightmap::HeightmapType, registry::BlockStateId};
use std::sync::Arc;

const BIOME: &str = "horizon_gensokyo_legacy:bamboo_forest_of_the_lost";
const WATER: i32 = 63;

fn mix(mut n: u64) -> u64 {
    n = (n ^ (n >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
    n = (n ^ (n >> 27)).wrapping_mul(0x94d049bb133111eb);
    n ^ (n >> 31)
}

fn hash(seed: i64, salt: u64, x: i32, z: i32) -> u64 {
    mix(seed as u64 ^ salt ^ mix(x as u64) ^ mix(z as u64 ^ 0x9e3779b97f4a7c15))
}

fn smooth(start: f64, end: f64, value: f64) -> f64 {
    let t = ((value - start) / (end - start)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn lerp(a: f64, b: f64, t: f64) -> f64 {
    a + (b - a) * t
}

fn noise(seed: i64, salt: u64, cell: i32, x: i32, z: i32) -> f64 {
    let [cx, cz] = [x, z].map(|p| p.div_euclid(cell));
    let [tx, tz] = [x, z].map(|p| smooth(0.0, f64::from(cell), f64::from(p.rem_euclid(cell))));
    let at = |dx, dz| (hash(seed, salt, cx + dx, cz + dz) >> 11) as f64 / (1u64 << 53) as f64;
    lerp(
        lerp(at(0, 0), at(1, 0), tx),
        lerp(at(0, 1), at(1, 1), tx),
        tz,
    )
}

pub(crate) fn clearing(seed: i64, x: i32, z: i32) -> bool {
    noise(seed, 0x434c454152, 152, x, z) + 0.13 * noise(seed, 0x45444745, 37, x, z) > 0.83
}

fn landscape(seed: i64, x: i32, z: i32) -> (f64, f64) {
    let hills = smooth(0.54, 0.89, noise(seed, 0x48494c4c, 368, x, z));
    let dry = 67.0
        + 7.0 * noise(seed, 0x504c41494e, 138, x, z)
        + 3.0 * noise(seed, 0x53555246, 44, x, z)
        + hills * (24.0 + 17.0 * noise(seed, 0x5249444745, 92, x, z));
    // Meandering contour streams, shallow ponds and wider lake basins share
    // the vanilla Overworld water table. Aquifers and cave carving run normally.
    let warp = (noise(seed, 0x4d45414e, 99, x, z) * 58.0) as i32 - 29;
    let stream = (noise(seed, 0x53545245414d, 192, x + warp, z - warp) - 0.49).abs();
    let channel = 1.0 - smooth(0.018, 0.13, stream);
    let pond = smooth(0.72, 0.87, noise(seed, 0x504f4e44, 62, x, z));
    let lake = smooth(0.67, 0.89, noise(seed, 0x4c414b45, 225, x, z));
    let wet = channel.max(pond).max(lake);
    let bed = f64::from(WATER) - 2.0 - 6.0 * lake.max(pond * 0.45);
    (lerp(dry, bed, wet * (1.0 - 0.8 * hills)), wet)
}

struct Blocks {
    air: BlockStateId,
    stone: BlockStateId,
    dirt: BlockStateId,
    grass: BlockStateId,
    water: BlockStateId,
    sand: BlockStateId,
    gravel: BlockStateId,
    bamboo: BlockStateId,
    leaves: [BlockStateId; 6],
}

impl Blocks {
    fn new(data: &GeneratorData) -> Option<Self> {
        let r = data.registry();
        let state = |name: &str| r.default_state(name);
        let leaf = state("lunatic:bamboo_leaves").or_else(|| state("minecraft:jungle_leaves"))?;
        let leaves = std::array::from_fn(|i| {
            let mut properties = r.state(leaf).unwrap().clone();
            properties
                .properties
                .insert("distance".into(), (i + 1).to_string().into());
            r.id(&properties).unwrap_or(leaf)
        });
        Some(Self {
            air: state("minecraft:air")?,
            stone: state("minecraft:stone")?,
            dirt: state("minecraft:dirt")?,
            grass: state("minecraft:grass_block")?,
            water: state("minecraft:water")?,
            sand: state("minecraft:sand")?,
            gravel: state("minecraft:gravel")?,
            bamboo: state("minecraft:bamboo_block")?,
            leaves,
        })
    }
}

fn first(chunk: &ProtoChunk, kind: HeightmapType, x: i32, z: i32) -> Option<i32> {
    chunk
        .terrain
        .heightmap(kind)?
        .first_available(x & 15, z & 15)
        .ok()
}

/// Local biome influence using the immutable stored quart palette in the
/// terrain window. A river or another biome is left completely untouched.
fn interior(region: &[ProtoChunk; 9], chunk_x: i32, chunk_z: i32, x: i32, y: i32, z: i32) -> f64 {
    let is_forest = |x: i32, z: i32| {
        let i = (z.div_euclid(16) - chunk_z + 1) * 3 + x.div_euclid(16) - chunk_x + 1;
        region[i as usize].biome_at(x, y, z) == BIOME
    };
    for radius in [4, 8, 12] {
        let diag = radius * 3 / 4;
        if [
            (radius, 0),
            (-radius, 0),
            (0, radius),
            (0, -radius),
            (diag, diag),
            (-diag, diag),
            (diag, -diag),
            (-diag, -diag),
        ]
        .into_iter()
        .any(|(dx, dz)| !is_forest(x + dx, z + dz))
        {
            return f64::from(radius) / 16.0;
        }
    }
    1.0
}

fn write(
    chunk: &mut ProtoChunk,
    x: i32,
    y: i32,
    z: i32,
    state: BlockStateId,
) -> Result<(), GeneratorError> {
    chunk
        .terrain
        .set_block_worldgen(x, y, z, state)
        .map(|_| ())
        .map_err(|e| GeneratorError::Resource(e.to_string()))
}

fn paint_canopy(
    chunk: &mut ProtoChunk,
    blocks: &Blocks,
    seed: i64,
    x: i32,
    z: i32,
    floor: i32,
    edge: f64,
) -> Result<(), GeneratorError> {
    const GRID: i32 = 8;
    let [cx, cz] = [x, z].map(|n| n.div_euclid(GRID));
    let rise = 13.0 + 7.0 * noise(seed, 0x43414e4f5059, 76, x, z);
    let mut crown = None;
    let mut stem = false;
    for dz in -1..=1 {
        for dx in -1..=1 {
            let [gx, gz] = [cx + dx, cz + dz];
            let pick = hash(seed, 0x47524f5645, gx, gz);
            let ax = gx * GRID + 2 + (pick % 5) as i32;
            let az = gz * GRID + 2 + ((pick >> 8) % 5) as i32;
            if clearing(seed, ax, az) {
                continue;
            }
            let [lx, lz] = [x - ax, z - az];
            let radius_x = 5.3 + ((pick >> 16) % 19) as f64 / 10.0;
            let radius_z = 5.3 + ((pick >> 24) % 19) as f64 / 10.0;
            let profile = (f64::from(lx) / radius_x).powi(2) + (f64::from(lz) / radius_z).powi(2);
            stem |= (lx == 0 && lz == 0) || (lx == -1 && lz == 1 && pick & 8 == 0);
            if profile <= 1.0 {
                let bulge = 2.6 * (1.0 - profile);
                if crown.is_none_or(|(best, _, _)| bulge > best) {
                    crown = Some((bulge, profile, lx.abs() + lz.abs()));
                }
            }
        }
    }
    let Some((bulge, profile, distance)) = crown else {
        return Ok(());
    };
    let roof = floor + (lerp(9.0, rise, edge) + bulge).round() as i32;
    if roof >= chunk.terrain.min_y() + chunk.terrain.height() {
        return Ok(());
    }
    if stem {
        for y in floor + 1..=roof {
            if chunk.block(x, y, z) == blocks.air {
                write(chunk, x, y, z, blocks.bamboo)?;
            }
        }
    }
    let depth = 1 + (3.0 * (1.0 - profile)).round() as i32;
    for y in roof - depth..=roof {
        if chunk.block(x, y, z) == blocks.air {
            let distance = (distance + roof - y).clamp(1, 6) as usize;
            write(chunk, x, y, z, blocks.leaves[distance - 1])?;
        }
    }
    Ok(())
}

pub(crate) fn decorate(
    data: &Arc<GeneratorData>,
    seed: i64,
    region: &mut [ProtoChunk; 9],
) -> Result<(), GeneratorError> {
    let center = &region[4];
    if center.is_decorated() || center.terrain.is_upgrading() {
        return Ok(());
    }
    let (cx, cz) = (center.position().x, center.position().z);
    let mut columns = Vec::new();
    for lz in 0..16 {
        for lx in 0..16 {
            let [x, z] = [cx * 16 + lx, cz * 16 + lz];
            let Some(top) = first(center, HeightmapType::OceanFloorWg, x, z) else {
                continue;
            };
            if !(57..=150).contains(&top)
                || center.biome_at(x, top, z) != BIOME
                || first(center, HeightmapType::WorldSurfaceWg, x, z)
                    .is_some_and(|surface| surface > top)
            {
                continue;
            }
            columns.push((x, z, top - 1, interior(region, cx, cz, x, top, z)));
        }
    }
    if columns.is_empty() {
        return Ok(());
    }
    let Some(blocks) = Blocks::new(data) else {
        return Ok(());
    };
    // Keep jigsaw and vanilla structure starts on the terrain fitted for them.
    let structures: Vec<_> = region[4]
        .structures()
        .into_iter()
        .map(|(_, _, min, max)| (min, max))
        .collect();
    let chunk = &mut region[4];
    for (x, z, old, edge) in columns {
        if structures.iter().any(|(min, max)| {
            x >= min[0] - 4 && x <= max[0] + 4 && z >= min[2] - 4 && z <= max[2] + 4
        }) {
            continue;
        }
        let (height, wet) = landscape(seed, x, z);
        let floor = lerp(f64::from(old), height, edge).round() as i32;
        let floor = floor.clamp(old - 25, old + 18);
        let flooded = floor < WATER && wet > 0.58 && edge >= 0.5;
        let cap = if flooded {
            if noise(seed, 0x424544, 24, x, z) > 0.46 {
                blocks.gravel
            } else {
                blocks.sand
            }
        } else {
            blocks.grass
        };
        // Shape the upper surface only. The vanilla carvers and aquifers below
        // stay intact. The sloping banks follow the same continuous field.
        if floor < old {
            for y in (floor + 1..=old).rev() {
                write(chunk, x, y, z, blocks.air)?;
            }
        } else if floor > old {
            for y in old..floor {
                write(
                    chunk,
                    x,
                    y,
                    z,
                    if y + 3 >= floor {
                        blocks.dirt
                    } else {
                        blocks.stone
                    },
                )?;
            }
        }
        if floor != old || flooded {
            write(chunk, x, floor, z, cap)?;
        }
        if flooded {
            for y in floor + 1..=WATER {
                write(chunk, x, y, z, blocks.water)?;
            }
        } else if !clearing(seed, x, z) {
            paint_canopy(chunk, &blocks, seed, x, z, floor, edge)?;
        }
    }
    Ok(())
}
