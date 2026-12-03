// Taller bamboo for the Bamboo Forest of the Lost.
use super::{NativeAlgorithm, NativeRandom, NativeWorld, PlacementQueryError};
use crate::chunk::BlockState;
use crate::heightmap::HeightmapType;
use crate::registry::BlockStateId;
use crate::worldgen::{DecodeError, block_feature::FeatureBlockBindings};
use std::collections::BTreeSet;

#[derive(Debug)]
pub struct LostBamboo {
    plants: [[BlockStateId; 4]; 2],
    air: [BlockStateId; 3],
    soil: BTreeSet<BlockStateId>,
    podzol_soil: BTreeSet<BlockStateId>,
    podzol: BlockStateId,
    probability: f64,
}

impl LostBamboo {
    pub fn decode(json: &str, bindings: &FeatureBlockBindings<'_>) -> Result<Self, DecodeError> {
        let json: serde_json::Value = serde_json::from_str(json)?;
        let probability = json["podzol_probability"]
            .as_f64()
            .filter(|p| (0.0..=1.0).contains(p))
            .ok_or(DecodeError::Field("Lost Bamboo podzol probability"))?;
        let registry = bindings.registry();
        let bind = |name: &str, leaves: &str, stage: &str| {
            registry
                .resolve(&BlockState {
                    name: format!("horizon_gensokyo_legacy:{name}"),
                    properties: [("age", "1"), ("leaves", leaves), ("stage", stage)]
                        .into_iter()
                        .map(|(k, v)| (k.into(), v.into()))
                        .collect(),
                })
                .map_err(|e| DecodeError::Registry(e.to_string()))
        };
        let plant = |name| -> Result<_, DecodeError> {
            Ok([
                bind(name, "none", "0")?,
                bind(name, "small", "0")?,
                bind(name, "large", "0")?,
                bind(name, "large", "1")?,
            ])
        };
        let air = bindings.air;
        let blocks = |tag: &str| {
            bindings
                .tags
                .get(tag)
                .map(|s| (**s).clone())
                .unwrap_or_default()
        };
        let mut soil = blocks("minecraft:supports_bamboo");
        if let Some(stalks) = bindings
            .tags
            .get("horizon_gensokyo_legacy:bamboo_stalks_and_shoots")
        {
            soil.retain(|state| !stalks.contains(state));
        }
        Ok(Self {
            plants: [
                plant("bamboo_of_the_lost")?,
                plant("bushy_bamboo_of_the_lost")?,
            ],
            air,
            soil,
            podzol_soil: blocks("minecraft:beneath_bamboo_podzol_replaceable"),
            podzol: registry
                .default_state("minecraft:podzol")
                .ok_or(DecodeError::Field("Lost Bamboo podzol state"))?,
            probability,
        })
    }
}

impl NativeAlgorithm for LostBamboo {
    fn place(
        &self,
        world: &mut dyn NativeWorld,
        random: &mut dyn NativeRandom,
        origin: [i32; 3],
    ) -> Result<bool, PlacementQueryError> {
        let [x, y, z] = origin;
        if y <= world.min_y()?
            || !self.air.contains(&world.block(origin)?)
            || !self.soil.contains(&world.block([x, y - 1, z])?)
        {
            return Ok(false);
        }

        use crate::worldgen::biome_temperature::biome_info_noise;
        let seed = world.context().world_seed()? as u64;
        let patch = biome_info_noise(
            f64::from(x) / 16.0 + f64::from(seed as u16),
            f64::from(z) / 16.0 + f64::from((seed >> 32) as u16),
        );
        let plant = &self.plants[usize::from(patch > 0.21)];
        let height = (random.int(12)? + 5) * 2;
        if f64::from(random.float()) < self.probability {
            let radius = random.int(4)? + 1;
            for dx in -radius..=radius {
                for dz in -radius..=radius {
                    if dx * dx + dz * dz > radius * radius {
                        continue;
                    }
                    let px = x + dx;
                    let pz = z + dz;
                    let py = world
                        .context()
                        .height(HeightmapType::WorldSurface, px, pz)?
                        - 1;
                    let at = [px, py, pz];
                    if self.podzol_soil.contains(&world.block(at)?) {
                        world.set(at, self.podzol, 2)?;
                    }
                }
            }
        }

        let mut length = 0;
        let max_y = world.max_y()?;
        while length < height
            && y + length <= max_y
            && self.air.contains(&world.block([x, y + length, z])?)
        {
            length += 1;
        }
        for i in 0..length {
            let state = match length - i {
                1 => plant[3],
                2 => plant[2],
                3 => plant[1],
                _ => plant[0],
            };
            world.set([x, y + i, z], state, 2)?;
        }
        Ok(length > 0)
    }
}
