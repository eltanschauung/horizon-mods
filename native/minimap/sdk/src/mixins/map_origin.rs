fn map_origin(position: (f32, f32)) -> (f32, f32) {
    minimap::state::MAP_ORIGIN.set(position);
    position
}
