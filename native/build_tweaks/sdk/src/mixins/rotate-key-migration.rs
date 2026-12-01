// Reset the saved binding once, before the title screen presents the controls.
fn reset_rotation_key(game: &mut Game<'_>) {
    if !game.on("build_tweaks") {
        return;
    }

    let dir = Game::game_dir();
    let marker = dir.join(".horizon/build-tweaks-rotate-default-v1");
    if marker.is_file() {
        return;
    }

    let mut mods = game.settings.mods.clone();
    mods.reset_binding("build_tweaks", "rotate");
    if mods != game.settings.mods {
        let path = dir.join("horizon-mods.txt");
        let pending = dir.join(format!(".horizon-mods.rotate-{}.tmp", std::process::id()));
        if std::fs::write(&pending, mods.serialize())
            .and_then(|()| std::fs::rename(&pending, path))
            .is_err()
        {
            let _ = std::fs::remove_file(pending);
            return;
        }
        game.settings.mods = mods;
    }

    if let Some(parent) = marker.parent()
        && std::fs::create_dir_all(parent).is_ok()
    {
        let _ = std::fs::write(marker, b"done\n");
    }
}
