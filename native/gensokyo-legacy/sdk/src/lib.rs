use mod_api::{Hooks, Registrar, RegistrationContext};

mod bamboo;

#[derive(Default)]
struct GensokyoLegacy;

#[mod_api::horizon_mod]
impl Hooks for GensokyoLegacy {
    fn register(&self, registry: &mut dyn Registrar, _: &RegistrationContext) {
        for (name, height) in bamboo::VARIANTS {
            let key = registry.block_key(name);
            registry.block_part(key, bamboo::LostBamboo(name, height));
        }
    }

    fn loot_function(&self, event: &mut mod_api::LootFunctionEvent<'_>) {
        if event.kind != "horizon_gensokyo_legacy:cap_mvs_enchantments" {
            return;
        }
        for (id, value) in &mut event.stack.components {
            if matches!(id.as_str(), "minecraft:enchantments" | "minecraft:stored_enchantments")
                && let Some(mod_api::Tag::Compound(levels)) = value
            {
                for level in levels.values_mut() {
                    if let mod_api::Tag::Int(rank) = level {
                        *rank = (*rank).min(2);
                    }
                }
            }
        }
    }
}
