// SPDX-License-Identifier: MIT
pub mod catalog;
use mod_api::{self, ClientHost, Hooks, MusicEvent};

#[derive(Default)]
struct ClassicMusic;

#[mod_api::horizon_mod]
impl Hooks for ClassicMusic {
    fn register(&self, registry: &mut dyn mod_api::Registrar, cx: &mod_api::RegistrationContext) {
        for track in catalog::TRACKS {
            if let Err(error) = registry.register_setting(mod_api::SettingSpec::toggle(
                track.key,
                format!("classic_music.track.{}", track.key),
                track.default_enabled,
            )) {
                cx.refuse(&format!("Track setting: {error:?}"));
            }
        }
    }
    fn music(&self, _host: &dyn ClientHost, event: &mut MusicEvent<'_>) {
        if let Some(music) = event.music.as_mut()
            && let Some(playlist) = classic_playlist(&music.sound)
        {
            music.sound = playlist.into();
        }
    }
}

/// Select the playlist while keeping vanilla's chosen delay range and volume.
fn classic_playlist(event: &str) -> Option<&'static str> {
    let event = event.strip_prefix("minecraft:music.")?;
    Some(match event {
        "menu" => "classic_music:music.menu",
        "end" => "classic_music:music.end",
        "dragon" => "classic_music:music.dragon",
        "credits" => "classic_music:music.credits",
        "nether" => "classic_music:music.nether",
        event if event.starts_with("nether.") => "classic_music:music.nether",
        _ => "classic_music:music.overworld",
    })
}
