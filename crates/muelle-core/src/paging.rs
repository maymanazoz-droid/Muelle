//! Turning Launchpad's pages with a wheel or a touchpad.
//!
//! A mouse wheel moves in notches of 120 and turns a page per notch. A
//! precision touchpad sends many small deltas, on both axes; the page
//! follows the fingers, and when they stop it turns if it was pulled far
//! enough, or springs back. Once a page has turned, the rest of that
//! gesture (the touchpad's inertia) is ignored, so one swipe is one page.

/// Wheel units that pull a page all the way across.
pub const UNITS_PER_PAGE: f32 = 960.0;
/// A pull past this part of a page turns it when the fingers stop.
pub const TURN_AT: f32 = 0.15;
/// A pull past this part turns it at once.
pub const TURN_NOW: f32 = 0.5;
/// Quiet time that ends a touchpad gesture, milliseconds.
pub const GESTURE_END_MS: u32 = 110;
/// How far a page moves past the first or last one, as a part of the pull.
pub const EDGE_GIVE: f32 = 0.25;
/// One notch of a mouse wheel.
pub const NOTCH: i32 = 120;

/// What to do with a wheel event.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Step {
    /// Show the pages pulled by this part of a page (negative: toward the
    /// next page).
    Follow(f32),
    /// Turn by this many pages now.
    Turn(i32),
    /// Nothing to show.
    Ignore,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Swipe {
    /// The pull, as a part of a page; negative toward the next page.
    pull: f32,
    /// A page turned during this gesture: the rest of it is ignored.
    locked: bool,
}

impl Swipe {
    #[must_use]
    pub const fn new() -> Self {
        Self {
            pull: 0.0,
            locked: false,
        }
    }

    #[must_use]
    pub const fn pull(&self) -> f32 {
        self.pull
    }

    /// A wheel event: `delta` as Windows gives it (positive is up, or
    /// right for a horizontal wheel). `previous` and `next` say whether
    /// there is a page that way.
    pub fn wheel(&mut self, delta: i32, horizontal: bool, previous: bool, next: bool) -> Step {
        if delta == 0 {
            return Step::Ignore;
        }
        // Up and left go back; down and right go on.
        let forward = if horizontal { delta > 0 } else { delta < 0 };
        if delta % NOTCH == 0 && self.pull == 0.0 && !self.locked {
            let pages = delta.abs() / NOTCH;
            let by = if forward { pages } else { -pages };
            return if (forward && next) || (!forward && previous) {
                Step::Turn(by)
            } else {
                Step::Ignore
            };
        }
        if self.locked {
            return Step::Ignore;
        }
        let amount = delta.abs() as f32 / UNITS_PER_PAGE;
        self.pull += if forward { -amount } else { amount };
        self.pull = self.pull.clamp(-1.0, 1.0);
        if self.pull <= -TURN_NOW && next {
            return self.turned(1);
        }
        if self.pull >= TURN_NOW && previous {
            return self.turned(-1);
        }
        Step::Follow(resist(self.pull, previous, next))
    }

    fn turned(&mut self, by: i32) -> Step {
        self.pull = 0.0;
        self.locked = true;
        Step::Turn(by)
    }

    /// The fingers stopped: the page to turn by (0 springs back), and the
    /// next gesture starts afresh.
    pub fn end(&mut self, previous: bool, next: bool) -> i32 {
        let pull = std::mem::take(&mut self.pull);
        self.locked = false;
        if pull <= -TURN_AT && next {
            1
        } else if pull >= TURN_AT && previous {
            -1
        } else {
            0
        }
    }

    /// Whether a gesture is under way (something to settle when it ends).
    #[must_use]
    pub fn active(&self) -> bool {
        self.pull != 0.0 || self.locked
    }
}

/// The pull to show: past the first or last page it gives only a little.
#[must_use]
pub fn resist(pull: f32, previous: bool, next: bool) -> f32 {
    if (pull > 0.0 && !previous) || (pull < 0.0 && !next) {
        pull * EDGE_GIVE
    } else {
        pull
    }
}

/// A drag by the pointer of `moved` pixels over a page `width` wide, as a
/// pull, and the page to turn by when it is let go.
#[must_use]
pub fn drag_end(moved: f32, width: f32, previous: bool, next: bool) -> i32 {
    if width <= 0.0 {
        return 0;
    }
    let pull = moved / width;
    if pull <= -TURN_AT && next {
        1
    } else if pull >= TURN_AT && previous {
        -1
    } else {
        0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_mouse_wheel_turns_a_page_per_notch() {
        let mut swipe = Swipe::new();
        assert_eq!(swipe.wheel(-120, false, true, true), Step::Turn(1));
        assert_eq!(swipe.wheel(240, false, true, true), Step::Turn(-2));
        assert_eq!(swipe.wheel(-120, false, true, false), Step::Ignore);
        assert!(!swipe.active());
    }

    #[test]
    fn a_touchpad_follows_then_turns_when_it_stops() {
        let mut swipe = Swipe::new();
        // Two fingers to the left: the horizontal wheel goes right.
        for _ in 0..8 {
            assert!(matches!(swipe.wheel(25, true, true, true), Step::Follow(pull) if pull < 0.0));
        }
        assert!((swipe.pull() + 200.0 / UNITS_PER_PAGE).abs() < 1e-4);
        assert_eq!(swipe.end(true, true), 1);
        assert!(!swipe.active());
    }

    #[test]
    fn a_short_pull_springs_back() {
        let mut swipe = Swipe::new();
        swipe.wheel(-30, false, true, true);
        assert_eq!(swipe.end(true, true), 0);
    }

    #[test]
    fn a_long_pull_turns_at_once_and_ignores_the_inertia() {
        let mut swipe = Swipe::new();
        let mut turned = 0;
        for _ in 0..40 {
            if let Step::Turn(by) = swipe.wheel(-30, false, true, true) {
                turned += by;
            }
        }
        assert_eq!(turned, 1);
        assert_eq!(swipe.end(true, true), 0);
        // The next gesture turns again, here when it stops.
        for _ in 0..8 {
            swipe.wheel(-30, false, true, true);
        }
        assert_eq!(swipe.end(true, true), 1);
    }

    #[test]
    fn the_edges_give_a_little_and_do_not_turn() {
        let mut swipe = Swipe::new();
        let Step::Follow(shown) = swipe.wheel(100, false, false, true) else {
            panic!("expected a pull");
        };
        assert!((shown - 100.0 / UNITS_PER_PAGE * EDGE_GIVE).abs() < 1e-4);
        assert_eq!(swipe.end(false, true), 0);
    }

    #[test]
    fn a_pointer_drag_turns_past_its_threshold() {
        assert_eq!(drag_end(-300.0, 1000.0, true, true), 1);
        assert_eq!(drag_end(300.0, 1000.0, true, true), -1);
        assert_eq!(drag_end(-100.0, 1000.0, true, true), 0);
        assert_eq!(drag_end(-300.0, 1000.0, true, false), 0);
    }
}
