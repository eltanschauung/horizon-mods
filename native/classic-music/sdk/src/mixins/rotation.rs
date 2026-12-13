fn hook(game: &mut Game<'_>) {
    use crate::game::classic_tracks;
    use horizon_client::mod_list::NativeSettingValue;
    if !game.on("classic_music") {
        return;
    }
    let settings = game
        .settings
        .mods
        .installed
        .iter()
        .find(|m| m.id == "classic_music")
        .and_then(|m| m.native.as_ref())
        .map_or(&[][..], |page| page.settings.as_slice());
    let mut off = Vec::new();
    for (i, track) in classic_tracks::TRACKS.iter().enumerate() {
        let setting = settings
            .get(i)
            .filter(|s| s.key == track.key)
            .or_else(|| settings.iter().find(|s| s.key == track.key));
        let enabled = match setting.map(|s| &s.value) {
            Some(NativeSettingValue::Toggle(value)) => *value,
            _ => track.default_enabled,
        };
        if !enabled {
            off.push(track.file.to_owned());
        }
    }
    if !off.is_empty() {
        if game.settings.extras.music_page {
            off.extend_from_slice(&game.settings.extras.music_off);
        }
        game.music.set_off(&off);
    }
}
