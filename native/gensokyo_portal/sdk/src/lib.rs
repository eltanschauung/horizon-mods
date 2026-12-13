#[derive(Default)]
struct GensokyoPortal;
#[mod_api::horizon_mod]
impl mod_api::Hooks for GensokyoPortal {
    fn add_pack_finders(
        &self,
        host: mod_api::HostSide<'_>,
        event: &mut mod_api::AddPackFindersEvent<'_>,
    ) {
        if !matches!(host, mod_api::HostSide::Client(_))
            || event.packs.pack_type() != mod_api::PackType::ClientResources
        {
            return;
        }
        // Keep the animated texture and Polytone's per-spawn colour rule together.
        let Ok(location) = mod_api::Identifier::parse(
            "gensokyo_portal:assets/gensokyo_portal/resourcepacks/portal",
        ) else {
            return;
        };
        let mut pack = mod_api::PackRegistration::new(
            location,
            mod_api::PackType::ClientResources,
            mod_api::Text::literal("Gensokyo Portal tint"),
        );
        pack.always_active = true;
        pack.hidden = true;
        let _ = event.packs.add_pack_finders(pack);
    }
}
