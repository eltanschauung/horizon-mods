//! The flight's movement, on the flier's own client: W goes where they look, up and down too.

/// Blocks a tick at speed 1.00, flying straight: about 16 blocks a second.
pub const CRUISE: f32 = 0.8;
/// Strafing, of cruising.
pub const STRAFE: f32 = 0.75;
/// Focus (shift), of everything.
pub const FOCUS: f32 = 0.35;

/// Vanilla's flight speed (`abilities.flyingSpeed`) that makes `speed` times the cruise:
/// flying, the input's push a tick is the flight speed, and the air keeps 91% of it each tick.
pub fn fly_speed(speed: f32) -> f32 {
    CRUISE * speed * (1.0 - 0.91) / 0.91 / 0.98
}

/// The movement input for a tick of flight: the forward input shortened by how far they look up or
/// down (the rest goes up or down), strafing at its share, all slowed in focus. `pitch` in degrees,
/// the game's: positive is down.
pub fn steer(forward: f32, strafe: f32, pitch: f32, focus: bool) -> (f32, f32) {
    let k = if focus { FOCUS } else { 1.0 };
    let p = pitch.to_radians();
    (forward * p.cos() * k, strafe * STRAFE * k)
}

/// The vertical speed (blocks a tick) a tick of flight wants: up looking up, with forward held.
pub fn climb(forward: f32, pitch: f32, focus: bool, speed: f32) -> f32 {
    let k = if focus { FOCUS } else { 1.0 };
    -pitch.to_radians().sin() * forward * CRUISE * speed * k
}

/// The push that brings a flier's vertical speed `vy` to `want` (flying, the air keeps 60% of it).
pub fn push_to(want: f32, vy: f32) -> f32 {
    (want / 0.6 - vy).clamp(-3.9, 3.9)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn level_flight_is_all_forward() {
        let (f, s) = steer(1.0, 1.0, 0.0, false);
        assert!((f - 1.0).abs() < 1e-6 && (s - STRAFE).abs() < 1e-6);
        assert!(climb(1.0, 0.0, false, 1.0).abs() < 1e-6);
    }

    #[test]
    fn looking_up_climbs_and_down_dives() {
        assert!(climb(1.0, -90.0, false, 1.0) > 0.79);
        assert!(climb(1.0, 90.0, false, 1.0) < -0.79);
        assert!(steer(1.0, 0.0, -90.0, false).0.abs() < 1e-6);
        assert!(
            climb(-1.0, -45.0, false, 1.0) < 0.0,
            "backwards looking up sinks"
        );
    }

    #[test]
    fn focus_slows_and_speed_scales() {
        assert!((climb(1.0, -90.0, true, 1.0) - CRUISE * FOCUS).abs() < 1e-4);
        assert!(fly_speed(1.25) > fly_speed(0.8));
        // At the speed's terminal velocity, the cruise.
        let accel = fly_speed(1.0) * 0.98;
        assert!((accel * 0.91 / 0.09 - CRUISE).abs() < 1e-4);
    }
}
