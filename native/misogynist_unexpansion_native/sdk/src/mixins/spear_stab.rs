// STAB is kind 2. Preserve haste and fatigue adjustments to the base duration.
fn spear_stab(duration: i32, animation: SwingAnimation) -> i32 {
    if animation.kind == 2 && animation.duration > 6 {
        duration - (animation.duration - 6)
    } else {
        duration
    }
}
