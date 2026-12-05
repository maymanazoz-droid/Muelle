//! Dynamic wallpaper: the desktop picture follows Windows' light or dark
//! mode, as macOS' automatic desktop pictures do. Checked only when Windows
//! announces a settings change and when the choice changes, never on a
//! timer; the wallpaper is set on a worker thread, because Windows tells
//! every window about it before returning.

use std::sync::atomic::{AtomicU8, Ordering};

use muelle_config::Config;
use windows::{
    Win32::UI::WindowsAndMessaging::{
        SPI_SETDESKWALLPAPER, SPIF_SENDCHANGE, SPIF_UPDATEINIFILE, SystemParametersInfoW,
    },
    core::HSTRING,
};

const UNSET: u8 = 0;
const LIGHT: u8 = 1;
const DARK: u8 = 2;

/// The theme whose picture was last put on the desktop.
static APPLIED: AtomicU8 = AtomicU8::new(UNSET);

/// Forgets what was applied: the choice changed, so the current theme's
/// picture goes on again.
pub fn reset() {
    APPLIED.store(UNSET, Ordering::Relaxed);
}

/// Puts the current theme's picture on the desktop if it is not there yet.
pub fn sync(config: &Config) {
    let Some(dynamic) = &config.dynamic_wallpaper else {
        return;
    };
    let light = muelle_shell::system::uses_light_theme();
    let theme = if light { LIGHT } else { DARK };
    if APPLIED.swap(theme, Ordering::Relaxed) == theme {
        return;
    }
    let Some(path) = dynamic.for_theme(light) else {
        return;
    };
    if !std::path::Path::new(path).is_file() {
        muelle_shell::log::line("fondo dinámico: falta la imagen elegida");
        return;
    }
    let path = HSTRING::from(path);
    let _ = std::thread::Builder::new()
        .name("muelle-wallpaper".into())
        .spawn(move || {
            // SAFETY: The path is a live, NUL-terminated string; Windows
            // reads it and does not write to it.
            let set = unsafe {
                SystemParametersInfoW(
                    SPI_SETDESKWALLPAPER,
                    0,
                    Some(path.as_ptr().cast_mut().cast()),
                    SPIF_UPDATEINIFILE | SPIF_SENDCHANGE,
                )
            };
            if let Err(error) = set {
                muelle_shell::log::line(&format!("fondo dinámico: {error}"));
            }
        });
}
