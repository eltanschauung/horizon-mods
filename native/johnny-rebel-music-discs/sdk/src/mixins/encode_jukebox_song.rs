fn encode_jukebox_song(game: &mut Game<'_>) {
    let Some(host) = game.lan.as_mut() else {
        return;
    };
    let custom_positions: std::collections::HashSet<_> = game
        .lan_songs
        .iter()
        .filter_map(|(pos, song)| {
            let song = song.as_deref()?;
            mod_johnny_rebel_music_discs::encode_song(song)?;
            host.hub
                .registry_id("minecraft:jukebox_song", song)
                .is_none()
                .then_some(*pos)
        })
        .collect();
    if custom_positions.is_empty() {
        return;
    }
    // Keep every event at the same jukebox in sequence, including eject and replay
    // events in the same tick. The game handles all other queued jukeboxes.
    game.lan_songs.retain(|(pos, song)| {
        if !custom_positions.contains(pos) {
            return true;
        }
        if let Some(song) = song {
            let id = host
                .hub
                .registry_id("minecraft:jukebox_song", song)
                .or_else(|| mod_johnny_rebel_music_discs::encode_song(song));
            host.hub.level_event(1010, *pos, id.unwrap_or(0), None);
        } else {
            host.hub.level_event(1011, *pos, 0, None);
        }
        false
    });
}
