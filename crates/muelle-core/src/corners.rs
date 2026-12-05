//! Hot corners: the pointer resting in a corner of a display for a moment
//! acts once, and acts again only after it has left the corner.

use std::time::{Duration, Instant};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Corner {
    TopLeft,
    TopRight,
    BottomLeft,
    BottomRight,
}

/// A display, `(left, top, right, bottom)` in physical pixels, right and
/// bottom exclusive.
pub type Screen = (i32, i32, i32, i32);

/// How close to the very corner the pointer must be, in pixels.
pub const REACH: i32 = 2;

/// The corner of one of `screens` that `(x, y)` is in.
#[must_use]
pub fn corner_at(screens: &[Screen], x: i32, y: i32) -> Option<Corner> {
    let screen = screens
        .iter()
        .find(|(left, top, right, bottom)| x >= *left && x < *right && y >= *top && y < *bottom)?;
    let (left, top, right, bottom) = *screen;
    let near_left = x < left + REACH;
    let near_right = x >= right - REACH;
    let near_top = y < top + REACH;
    let near_bottom = y >= bottom - REACH;
    match (near_left, near_right, near_top, near_bottom) {
        (true, _, true, _) => Some(Corner::TopLeft),
        (_, true, true, _) => Some(Corner::TopRight),
        (true, _, _, true) => Some(Corner::BottomLeft),
        (_, true, _, true) => Some(Corner::BottomRight),
        _ => None,
    }
}

/// Follows the pointer and says when a corner fires.
#[derive(Debug, Default)]
pub struct Dwell {
    /// The corner the pointer is in, since when, and whether it fired.
    current: Option<(Corner, Instant, bool)>,
}

impl Dwell {
    /// The pointer is now in `corner` (or none). Returns how long to wait
    /// before calling `check`, when a corner was just entered.
    pub fn moved(
        &mut self,
        corner: Option<Corner>,
        now: Instant,
        delay: Duration,
    ) -> Option<Duration> {
        match (corner, self.current) {
            (None, _) => {
                self.current = None;
                None
            }
            (Some(corner), Some((was, _, _))) if was == corner => None,
            (Some(corner), _) => {
                self.current = Some((corner, now, false));
                Some(delay)
            }
        }
    }

    /// The corner to act on now, once per visit.
    pub fn check(&mut self, now: Instant, delay: Duration) -> Option<Corner> {
        let (corner, since, fired) = self.current.as_mut()?;
        if *fired || now.duration_since(*since) < delay {
            return None;
        }
        *fired = true;
        Some(*corner)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SCREENS: [Screen; 2] = [(0, 0, 1920, 1080), (1920, 0, 3840, 1080)];

    #[test]
    fn corners_of_each_display() {
        assert_eq!(corner_at(&SCREENS, 0, 0), Some(Corner::TopLeft));
        assert_eq!(corner_at(&SCREENS, 1919, 1079), Some(Corner::BottomRight));
        assert_eq!(corner_at(&SCREENS, 1920, 1079), Some(Corner::BottomLeft));
        assert_eq!(corner_at(&SCREENS, 3839, 0), Some(Corner::TopRight));
        assert_eq!(corner_at(&SCREENS, 960, 1079), None);
        assert_eq!(corner_at(&SCREENS, 5000, 0), None);
    }

    #[test]
    fn fires_once_after_the_delay_and_again_after_leaving() {
        let delay = Duration::from_millis(250);
        let start = Instant::now();
        let mut dwell = Dwell::default();
        assert_eq!(
            dwell.moved(Some(Corner::BottomLeft), start, delay),
            Some(delay)
        );
        assert_eq!(dwell.check(start + Duration::from_millis(100), delay), None);
        // Moving within the same corner does not restart the wait.
        assert_eq!(
            dwell.moved(
                Some(Corner::BottomLeft),
                start + Duration::from_millis(120),
                delay
            ),
            None
        );
        let fire_at = start + Duration::from_millis(260);
        assert_eq!(dwell.check(fire_at, delay), Some(Corner::BottomLeft));
        assert_eq!(dwell.check(fire_at + delay, delay), None);
        dwell.moved(None, fire_at + delay, delay);
        let back = fire_at + delay * 2;
        dwell.moved(Some(Corner::BottomLeft), back, delay);
        assert_eq!(dwell.check(back + delay, delay), Some(Corner::BottomLeft));
    }

    #[test]
    fn passing_through_does_not_fire() {
        let delay = Duration::from_millis(250);
        let start = Instant::now();
        let mut dwell = Dwell::default();
        dwell.moved(Some(Corner::TopRight), start, delay);
        dwell.moved(None, start + Duration::from_millis(50), delay);
        assert_eq!(dwell.check(start + delay * 2, delay), None);
    }
}
