fn suppress_own_arrow(visible: Option<crate::hud::Rect>) -> Option<crate::hud::Rect> {
    visible.filter(|_| !minimap::state::OWN_HEAD.get())
}
