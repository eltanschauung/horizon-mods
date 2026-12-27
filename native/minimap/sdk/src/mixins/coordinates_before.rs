fn coordinates_before(corners: &mut Corners, look: &MinimapLook) {
    let lines = minimap::state::COORDINATES.with(|c| c.borrow().as_deref().map_or(0, |t| t.lines().count()));
    if !look.corner.top() && lines > 0 {
        corners.place(look.corner, look.size, 2.0 + 5.0 * lines as f32);
    }
}
