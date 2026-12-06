fn edition_banner(game: &Game<'_>, batch: &mut HudBatch) {
    let sprites = &game.gui.atlas.sprites;
    let (Some(original), Some(replacement)) = (
        sprites.get("gui/title/edition"),
        sprites.get("rust_edition_logo:gui/title/edition"),
    ) else {
        return;
    };

    // Remap the banner's existing quad, retaining the title renderer's crop and layout.
    for vertex in &mut batch.vertices {
        let [u, v] = vertex.uv;
        if (original.u0..=original.u1).contains(&u) && (original.v0..=original.v1).contains(&v) {
            let x = (u - original.u0) / (original.u1 - original.u0);
            let y = (v - original.v0) / (original.v1 - original.v0);
            vertex.uv = [
                replacement.u0 + x * (replacement.u1 - replacement.u0),
                replacement.v0 + y * (replacement.v1 - replacement.v0),
            ];
        }
    }
}
