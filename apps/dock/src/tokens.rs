//! Design tokens shared by everything Muelle draws in its macOS style: the
//! dock, the menu bar, its menus and panels, Launchpad and Spotlight.
//!
//! One place for corner radii, hairlines, spacing and type sizes, so every
//! surface agrees. Colors come from the theme (`scene::Theme`), which already
//! follows Windows' light or dark mode and its transparency setting.
//!
//! `Config::macos_style` switches these on; off, each surface keeps the
//! proportions it had before.

use std::sync::atomic::{AtomicBool, Ordering};

use windows::UI::Color;

static MACOS_STYLE: AtomicBool = AtomicBool::new(true);

pub fn set_macos_style(on: bool) {
    MACOS_STYLE.store(on, Ordering::Relaxed);
}

static ICON_PLATES: AtomicBool = AtomicBool::new(true);

pub fn set_icon_plates(on: bool) {
    ICON_PLATES.store(on, Ordering::Relaxed);
}

/// Whether free-form icons sit on a plate (`Config::icon_plates`).
#[must_use]
pub fn icon_plates() -> bool {
    ICON_PLATES.load(Ordering::Relaxed)
}

/// Whether surfaces use the macOS proportions below.
#[must_use]
pub fn macos_style() -> bool {
    #[cfg(test)]
    if let Some(on) = TEST_STYLE.with(std::cell::Cell::get) {
        return on;
    }
    MACOS_STYLE.load(Ordering::Relaxed)
}

#[cfg(test)]
thread_local! {
    static TEST_STYLE: std::cell::Cell<Option<bool>> = const { std::cell::Cell::new(None) };
}

/// Runs `test` with the macOS style on or off on this thread only, so tests
/// running side by side do not see each other's choice.
#[cfg(test)]
#[allow(dead_code)]
pub fn with_macos_style<T>(on: bool, test: impl FnOnce() -> T) -> T {
    let before = TEST_STYLE.with(|style| style.replace(Some(on)));
    let result = test();
    TEST_STYLE.with(|style| style.set(before));
    result
}

/// Logical pixels unless stated otherwise.
pub mod size {
    /// The dock's corner radius as a fraction of its height: about 20 px for
    /// 48 px icons, as on macOS.
    pub const DOCK_RADIUS: f32 = 0.30;
    /// The hairline around glass surfaces, in logical pixels: half a pixel,
    /// at least one physical pixel.
    pub const HAIRLINE: f32 = 0.5;
    /// Panels hanging from the menu bar (Control Center, calendar).
    pub const PANEL_RADIUS: f32 = 14.0;
    /// Tiles inside Control Center.
    pub const TILE_RADIUS: f32 = 11.0;
    /// Launchpad and Spotlight.
    pub const LAUNCHPAD_ICON: f32 = 72.0;
    pub const SPOTLIGHT_WIDTH: f32 = 680.0;
    pub const SPOTLIGHT_RADIUS: f32 = 16.0;
    pub const SPOTLIGHT_ROW: f32 = 40.0;
}

/// Type sizes, in points at 96 DPI.
pub mod font {
    /// Menu bar items and menus.
    pub const BODY: f32 = 13.0;
    pub const SMALL: f32 = 11.0;
    /// The Spotlight query.
    pub const SEARCH: f32 = 22.0;
}

/// Durations in milliseconds, for panels and menus appearing: a fade with
/// a scale from 0.96, eased out, as macOS does.
pub mod motion {
    #[allow(unused_imports)]
    pub use muelle_core::motion::{
        EASE, OPEN_MS as PANEL_IN_MS, PAGE_MS, SCALE_DONE, START_SCALE as PANEL_START_SCALE,
    };
}

pub const fn rgba(r: u8, g: u8, b: u8, a: u8) -> Color {
    Color {
        A: a,
        R: r,
        G: g,
        B: b,
    }
}

/// The hairline's brightness around glass, from its top-left to its
/// bottom-right corner: light catches the top edge a little more.
#[must_use]
pub fn hairline_rim(light: bool) -> [u8; 4] {
    if light {
        [150, 70, 60, 120]
    } else {
        [84, 40, 32, 64]
    }
}

/// The ink of the running indicator under an app, as macOS draws it.
#[must_use]
pub fn indicator(light: bool) -> Color {
    if light {
        rgba(0, 0, 0, 150)
    } else {
        rgba(255, 255, 255, 190)
    }
}

/// macOS blue, used where Windows gives no accent color.
pub const ACCENT_FALLBACK: Color = rgba(10, 132, 255, 255);

/// The user's Windows accent color, or macOS blue.
#[must_use]
pub fn accent() -> Color {
    muelle_shell::system::accent_color().map_or(ACCENT_FALLBACK, |[r, g, b]| rgba(r, g, b, 255))
}

/// Hairline separators inside panels and menus.
#[must_use]
pub fn separator(light: bool) -> Color {
    if light {
        rgba(0, 0, 0, 28)
    } else {
        rgba(255, 255, 255, 32)
    }
}

/// Control Center tiles over the panel's glass.
#[must_use]
pub fn tile(light: bool) -> Color {
    if light {
        rgba(255, 255, 255, 120)
    } else {
        rgba(255, 255, 255, 22)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dock_radius_is_macos_like_for_48px_icons() {
        // 48 px icons with 9 px padding make a 66 px tall dock.
        let radius = 66.0 * size::DOCK_RADIUS;
        assert!((18.0..=22.0).contains(&radius), "{radius}");
    }

    #[test]
    fn hairline_is_subtler_than_the_glass_rim() {
        for light in [true, false] {
            assert!(hairline_rim(light).iter().all(|alpha| *alpha <= 150));
        }
    }
}
