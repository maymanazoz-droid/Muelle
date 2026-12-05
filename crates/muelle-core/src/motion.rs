//! How Muelle's surfaces open: one eased motion that ends exactly at rest.
//!
//! A panel fades in and grows from a little under its size. The growth
//! ends before the fade does and then holds at exactly 1, so text and icons
//! are drawn at their own pixels for the last part of the opening instead
//! of creeping through a long, nearly flat tail and turning sharp at the
//! very end (the "settling" an expo curve gives).

/// The whole opening, milliseconds.
pub const OPEN_MS: i64 = 200;
/// The size it grows from.
pub const START_SCALE: f32 = 0.97;
/// The part of the opening by which it has reached its size.
pub const SCALE_DONE: f32 = 0.75;
/// The page slide in Launchpad, milliseconds.
pub const PAGE_MS: i64 = 260;
/// Ease-out cubic: fast start, a definite end, no overshoot.
pub const EASE: [f32; 4] = [0.2, 0.8, 0.4, 1.0];

/// The eased progress at `t` (0..=1) of the cubic bezier `EASE`.
#[must_use]
pub fn ease(t: f32) -> f32 {
    let [x1, y1, x2, y2] = EASE;
    let t = t.clamp(0.0, 1.0);
    // Solve x(s) = t for the curve parameter s by bisection.
    let point = |s: f32, a: f32, b: f32| {
        let u = 1.0 - s;
        3.0 * u * u * s * a + 3.0 * u * s * s * b + s * s * s
    };
    let (mut low, mut high) = (0.0f32, 1.0f32);
    for _ in 0..40 {
        let middle = f32::midpoint(low, high);
        if point(middle, x1, x2) < t {
            low = middle;
        } else {
            high = middle;
        }
    }
    point(f32::midpoint(low, high), y1, y2)
}

/// The scale at `elapsed` milliseconds into the opening.
#[must_use]
pub fn scale_at(elapsed: f32) -> f32 {
    let done = OPEN_MS as f32 * SCALE_DONE;
    START_SCALE + (1.0 - START_SCALE) * ease(elapsed / done)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_curve_never_overshoots_and_ends_at_one() {
        let mut previous = 0.0;
        for step in 0..=1000 {
            let value = ease(step as f32 / 1000.0);
            assert!(value <= 1.0 + 1e-4, "overshoots at {step}");
            assert!(value + 1e-4 >= previous, "goes back at {step}");
            previous = value;
        }
        assert!((ease(1.0) - 1.0).abs() < 1e-3);
        assert!(ease(0.0).abs() < 1e-3);
    }

    #[test]
    fn the_size_is_reached_early_and_held() {
        let done = OPEN_MS as f32 * SCALE_DONE;
        assert!((scale_at(0.0) - START_SCALE).abs() < 1e-4);
        assert!((scale_at(done) - 1.0).abs() < 1e-3);
        for elapsed in [done, done + 10.0, OPEN_MS as f32] {
            assert!((scale_at(elapsed) - 1.0).abs() < 1e-3);
        }
    }

    #[test]
    fn no_long_flat_tail() {
        // In the last tenth of the growth it still moves visibly (an expo
        // curve moves under 0.5% there, which reads as settling).
        let moved = ease(1.0) - ease(0.9);
        assert!(moved > 0.002, "{moved}");
        // And most of the way is covered in the first half.
        assert!(ease(0.5) > 0.8);
    }
}
