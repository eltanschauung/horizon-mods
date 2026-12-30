// Seija turned over sees the world upside down: her view rolls half around.
fn rolled(value: glam::Mat4) -> glam::Mat4 {
    let roll = ::mod_thkaguyamod_native::seija::roll();
    if roll == 0.0 { value } else { glam::Mat4::from_rotation_z(roll) * value }
}
