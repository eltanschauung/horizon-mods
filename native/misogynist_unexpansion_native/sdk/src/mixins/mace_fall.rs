// A mace's smash adds three quarters of what vanilla adds for the height fallen (3 a block for the
// first three blocks, 1.5 for the next five, 0.75 after). Density's own part is kept whole.
fn mace_fall(value: f32, fall: f64) -> f32 {
    let base = if fall <= 3.0 {
        4.0 * fall
    } else if fall <= 8.0 {
        12.0 + 2.0 * (fall - 3.0)
    } else {
        22.0 + fall - 8.0
    };
    (f64::from(value) - base * 0.25).max(0.0) as f32
}
