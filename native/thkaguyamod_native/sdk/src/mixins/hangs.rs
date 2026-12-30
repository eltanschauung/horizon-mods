// Danmaku in Sakuya's stopped time neither moves nor ages, whichever mod it is of.
fn hangs(shot: &mut Projectile) -> ::core::ops::ControlFlow<Option<(bool, Hit)>> {
    if !::mod_thkaguyamod_native::sakuya::still(shot.id) {
        return ::core::ops::ControlFlow::Continue(());
    }
    shot.set_old_pos_and_rot();
    ::core::ops::ControlFlow::Break(Some((true, Hit::None)))
}
