// A spear's stab (its jab's swing) plays no longer than a sword's swing, 6 ticks, so it keeps up with
// the old combat mod's attack speed.
fn spear_stab(value: SwingAnimation) -> SwingAnimation {
    SwingAnimation { kind: value.kind, duration: value.duration.min(6) }
}
