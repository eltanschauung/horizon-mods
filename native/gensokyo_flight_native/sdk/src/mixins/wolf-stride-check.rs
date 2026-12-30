// The server's replay of a player's steps walks at the same speed: what weighs nothing isn't in use.
fn wolf_shield_stride_check(value: Option<(usize, u32)>) -> Option<(usize, u32)> {
    if value.is_some() && mod_gensokyo_flight_native::wolf::light() { None } else { value }
}
