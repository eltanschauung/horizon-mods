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
}
