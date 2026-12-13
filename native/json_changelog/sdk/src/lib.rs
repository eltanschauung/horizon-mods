use mod_api::{ConfigPath, Hooks, ServerHost, ServerTickEvent, ServerTickPhase};
use std::sync::atomic::{AtomicBool, Ordering};

#[derive(Default)]
struct Mod(AtomicBool);

#[mod_api::horizon_mod]
impl Hooks for Mod {
    fn server_tick(&self, host: &mut dyn ServerHost, event: &mut ServerTickEvent<'_>) {
        if !matches!(event.phase, ServerTickPhase::ServerTickEnd { .. })
            || self.0.swap(true, Ordering::Relaxed)
        {
            return;
        }
        let files = host.config_files();
        let Ok(path) = ConfigPath::new("changelog.json") else { return };
        if matches!(files.stat(&path), Ok(None))
            && files.write(&path, DEFAULT.as_bytes()).is_err()
        {
            eprintln!("JSON Changelog could not create changelog.json");
        }
    }
}

// The SDK grants config/<id>.json to its owner, hence the id changelog.
const DEFAULT: &str = r##"{
  "title": "Whalecraft News",
  "paragraphs": [
    "Welcome to Whalecraft! This project is still alive. Current status: working on website, streamlining launcher, migrating from a Horizon fork to using upstream. Stay tuned for server revival after sufficient gameplay additions are complete.",
    "What is Whalecraft anyway? This is a Touhou modpack and multiplayer server for the open source Minecraft decompilation called Horizon."
  ],
  "entries": [
    {
      "heading": "12/12/2026 - Horizon Mods - 8c0f2e2f2a",
      "changes": [
        "Bug fixes, quality of life changes for Magic Brooms, restored missing sounds for Touhou mob attacks and projectile collisions",
        "Added an Advertisements mod for useful server information printouts in chat",
        "Added mod settings for the Classic Music mod, allowing clients to enable/disable/preview any song"
      ]
    },
    {
      "heading": "11/12/2026 - Horizon - 1d61cda287",
      "changes": [
        "Add news area, collapsed changelog and project status explanation"
      ]
    },
    {
      "heading": "11/12/2026 - Horizon - 038ec8c347",
      "changes": [
        "Reworked launcher appearance to match Minecraft's old launcher",
        "Removed unused launcher functions and menus for streamlining"
      ]
    }
  ]
}
"##;
