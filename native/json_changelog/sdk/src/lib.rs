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
            && files.write(&path, include_bytes!("changelog.json")).is_err()
        {
            eprintln!("JSON Changelog could not create changelog.json");
        }
    }
}
