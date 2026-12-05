fn decode_jukebox_song(id: i32) -> ::core::ops::ControlFlow<Option<String>> {
    match mod_johnny_rebel_music_discs::decode_song(id) {
        Some(song) => ::core::ops::ControlFlow::Break(Some(song.to_owned())),
        None => ::core::ops::ControlFlow::Continue(()),
    }
}
