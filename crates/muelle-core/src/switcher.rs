//! The macOS app switcher (Command-Tab), on Alt+Tab: one icon per app, most
//! recently used first, the previous app chosen at once, Tab and Shift+Tab
//! (or the arrows) to move, release Alt to switch, Escape to stay.

/// A key event the keyboard hook passes on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key {
    /// Tab pressed; `alt` held, `back` with Shift.
    Tab {
        alt: bool,
        back: bool,
    },
    /// Either Alt key released.
    AltUp,
    Escape,
    Left,
    Right,
    Other,
}

/// What the hook does with a key.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    /// Not the switcher's: Windows handles it.
    Pass,
    /// Show the switcher, moving back from the start with Shift.
    Open { back: bool },
    /// Move the choice by this many apps.
    Step(i32),
    /// Switch to the chosen app.
    Commit,
    /// Close without switching.
    Cancel,
}

impl Action {
    /// Whether Windows must not see the key. Releasing Alt always reaches
    /// Windows, or it would think Alt is still held.
    #[must_use]
    pub const fn swallows(self) -> bool {
        matches!(self, Self::Open { .. } | Self::Step(_) | Self::Cancel)
    }
}

/// The hook's state: whether a switcher is showing for the held Alt.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Keys {
    active: bool,
}

impl Keys {
    /// No switcher showing.
    #[must_use]
    pub const fn new() -> Self {
        Self { active: false }
    }

    #[must_use]
    pub const fn active(self) -> bool {
        self.active
    }

    /// Forgets the switcher: it closed some other way (a click elsewhere).
    pub fn reset(&mut self) {
        self.active = false;
    }

    pub fn press(&mut self, key: Key) -> Action {
        match (self.active, key) {
            (false, Key::Tab { alt: true, back }) => {
                self.active = true;
                Action::Open { back }
            }
            (true, Key::Tab { alt: true, back }) => Action::Step(if back { -1 } else { 1 }),
            (true, Key::Left) => Action::Step(-1),
            (true, Key::Right) => Action::Step(1),
            (true, Key::AltUp) => {
                self.active = false;
                Action::Commit
            }
            (true, Key::Escape) => {
                self.active = false;
                Action::Cancel
            }
            _ => Action::Pass,
        }
    }
}

/// The first app chosen among `len`: the previous one (the app in front is
/// first), or the last one when going back.
#[must_use]
pub const fn first(len: usize, back: bool) -> usize {
    if len < 2 {
        0
    } else if back {
        len - 1
    } else {
        1
    }
}

/// `index` moved by `delta`, wrapping around `len` apps.
#[must_use]
pub fn step(index: usize, len: usize, delta: i32) -> usize {
    if len == 0 {
        return 0;
    }
    let len = len as i64;
    (index as i64 + i64::from(delta)).rem_euclid(len) as usize
}

/// Apps in the order of their front window, each with its windows front to
/// back, from windows listed front to back.
#[must_use]
pub fn apps<T: Copy>(windows: &[(T, &str)]) -> Vec<(String, Vec<T>)> {
    let mut apps: Vec<(String, Vec<T>)> = Vec::new();
    for &(window, app) in windows {
        match apps.iter_mut().find(|(id, _)| id == app) {
            Some((_, list)) => list.push(window),
            None => apps.push((app.to_owned(), vec![window])),
        }
    }
    apps
}

#[cfg(test)]
mod tests {
    use super::*;

    const TAB: Key = Key::Tab {
        alt: true,
        back: false,
    };

    #[test]
    fn alt_tab_opens_steps_and_switches_on_release() {
        let mut keys = Keys::default();
        assert_eq!(keys.press(TAB), Action::Open { back: false });
        assert!(keys.active());
        assert_eq!(keys.press(TAB), Action::Step(1));
        assert_eq!(
            keys.press(Key::Tab {
                alt: true,
                back: true
            }),
            Action::Step(-1)
        );
        assert_eq!(keys.press(Key::Left), Action::Step(-1));
        assert_eq!(keys.press(Key::Right), Action::Step(1));
        assert_eq!(keys.press(Key::Other), Action::Pass);
        assert_eq!(keys.press(Key::AltUp), Action::Commit);
        assert!(!keys.active());
        assert!(!Action::Commit.swallows());
    }

    #[test]
    fn escape_cancels_and_keys_pass_when_closed() {
        let mut keys = Keys::default();
        assert_eq!(
            keys.press(Key::Tab {
                alt: false,
                back: false
            }),
            Action::Pass
        );
        assert_eq!(keys.press(Key::AltUp), Action::Pass);
        assert_eq!(keys.press(Key::Escape), Action::Pass);
        assert_eq!(keys.press(Key::Left), Action::Pass);
        keys.press(TAB);
        assert_eq!(keys.press(Key::Escape), Action::Cancel);
        assert!(Action::Cancel.swallows() && !keys.active());
        keys.press(TAB);
        keys.reset();
        assert_eq!(keys.press(Key::Right), Action::Pass);
    }

    #[test]
    fn the_previous_app_is_chosen_first_and_choices_wrap() {
        assert_eq!(first(0, false), 0);
        assert_eq!(first(1, false), 0);
        assert_eq!(first(4, false), 1);
        assert_eq!(first(4, true), 3);
        assert_eq!(step(3, 4, 1), 0);
        assert_eq!(step(0, 4, -1), 3);
        assert_eq!(step(1, 4, 6), 3);
        assert_eq!(step(0, 0, 1), 0);
    }

    #[test]
    fn apps_follow_their_front_window() {
        let windows = [(1, "edge"), (2, "code"), (3, "edge"), (4, "files")];
        let apps = apps(&windows);
        assert_eq!(
            apps,
            [
                ("edge".to_owned(), vec![1, 3]),
                ("code".to_owned(), vec![2]),
                ("files".to_owned(), vec![4]),
            ]
        );
    }
}
