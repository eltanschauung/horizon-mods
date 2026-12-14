// Outside the imported map, never splice in the host world's terrain.
struct Empty;
impl mod_api::ChunkGenerator for Empty {
    fn build_terrain(&self, _: &mut dyn mod_api::ChunkAccess) {}
}

mod spawns;
#[derive(Default)]
struct GensokyoPortal {
    disable_hostiles: std::sync::atomic::AtomicBool,
}
#[mod_api::horizon_mod]
impl mod_api::Hooks for GensokyoPortal {
    // Both sides need the same dimension registry. Only servers read the map.
    fn register(&self, r: &mut dyn mod_api::Registrar, _: &mod_api::RegistrationContext) {
        r.register_chunk_generator("empty", Empty);
        r.register_dimension(
            "gensokyo",
            mod_api::DimensionSettings {
                generator: "gensokyo_portal:empty".into(),
                ..Default::default()
            },
        );
    }
    fn server_starting(
        &self,
        host: &mut dyn mod_api::ServerHost,
        _: &mut mod_api::ServerStartingEvent,
    ) {
        let enabled = spawns::load(&host.instance_dir().join("config")).unwrap_or_else(|e| {
            eprintln!("gensokyo_portal.cfg: {e}; using disable_vanilla_hostile_mobs=true");
            true
        });
        self.disable_hostiles
            .store(enabled, std::sync::atomic::Ordering::Relaxed);
    }

    fn potential_spawns(
        &self,
        host: &dyn mod_api::Host,
        event: &mut mod_api::PotentialSpawnsEvent<'_>,
    ) -> mod_api::Flow {
        if event.dimension != "gensokyo_portal:gensokyo" {
            return mod_api::Flow::Continue;
        }
        // Vanilla rolls jungle ocelots in the monster pool but counts them
        // toward the creature cap. After removing hostiles this otherwise
        // turns every monster attempt into an uncapped ocelot attempt.
        const OCELOT: &str = "minecraft:ocelot";
        if event.category == "monster" {
            event.entries.retain(|e| e.entity != OCELOT);
        } else if event.category == "creature"
            && !event.entries.is_empty()
            && !event.entries.iter().any(|e| e.entity == OCELOT)
            && let Some(biome) = host
                .level(event.dimension)
                .and_then(|l| l.biome_at(host, event.pos))
        {
            let max = match biome.as_str() {
                "minecraft:jungle" => 3,
                "minecraft:bamboo_jungle"
                | "biomesoplenty:rainforest"
                | "biomesoplenty:rocky_rainforest"
                | "horizon_gensokyo_legacy:bamboo_forest_of_the_lost" => 1,
                _ => return mod_api::Flow::Continue,
            };
            event.entries.push(mod_api::SpawnEntry {
                entity: OCELOT.into(),
                weight: 2,
                min: 1,
                max,
                constant: max == 1,
            });
        }
        mod_api::Flow::Continue
    }

    // Reject the selected mob, never redistribute disabled monsters' weights
    // to the rest of a mixed spawn list.
    fn mob_spawn_placement_check(
        &self,
        _: &dyn mod_api::Host,
        event: &mut mod_api::MobSpawnPlacementCheckEvent<'_>,
    ) {
        if self.filtered(event.dimension) && spawns::vanilla_monster(event.kind) {
            *event.result = mod_api::SpawnCheck::Fail;
        }
    }

    // Backstop spawn paths that skip vanilla placement checks.
    fn finalize_spawn(
        &self,
        _: &dyn mod_api::Host,
        event: &mut mod_api::FinalizeSpawnEvent<'_>,
    ) -> mod_api::Flow {
        if self.filtered(event.dimension) && spawns::vanilla_monster(event.kind) {
            event.spawn_cancelled = true;
        }
        mod_api::Flow::Continue
    }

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

impl GensokyoPortal {
    fn filtered(&self, dimension: &str) -> bool {
        dimension == "gensokyo_portal:gensokyo"
            && self
                .disable_hostiles
                .load(std::sync::atomic::Ordering::Relaxed)
    }
}
