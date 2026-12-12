fn hook(game: &mut Game<'_>) {
    use crate::game::classic_tracks;
    use horizon_client::mod_list::NativeSettingValue;
    if !game.on("classic_music") {
        return;
    }
    let Some(page) = game
        .settings
        .mods
        .installed
        .iter()
        .find(|m| m.id == "classic_music")
        .and_then(|m| m.native.as_ref())
    else {
        return;
    };
    let mut off = Vec::new();
    for setting in &page.settings {
        if matches!(setting.value, NativeSettingValue::Toggle(false))
            && let Some(track) = classic_tracks::TRACKS.iter().find(|t| t.key == setting.key)
        {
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
