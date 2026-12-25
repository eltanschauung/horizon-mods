// Override only the two ranges. Keep the engine's mob waypoints, batching,
// dimension transitions and attribute cache intact, including on unequip.
fn eye_locator(
    guest: &horizon_client::lan::guest::Guest,
) -> ::core::ops::ControlFlow<[Option<f64>; 2]> {
    if ::mod_thkaguyamod_native::eye::worn_by(guest.uuid) {
        ::core::ops::ControlFlow::Break([Some(0.0), Some(0.0)])
    } else {
        ::core::ops::ControlFlow::Continue(())
    }
}
