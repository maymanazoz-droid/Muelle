//! Safe mode for the running dock: decides it at start from the journal of
//! recent starts (`%APPDATA%\Muelle\starts.txt`) or from `--safe-mode`, and
//! forgets the start once the dock has run a minute or closed normally.

use std::{
    path::PathBuf,
    sync::atomic::{AtomicBool, Ordering},
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use muelle_config::Config;
use muelle_core::safe_mode;

pub const FLAG: &str = "--safe-mode";

static ON: AtomicBool = AtomicBool::new(false);

fn journal() -> PathBuf {
    muelle_config::default_path().with_file_name("starts.txt")
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |since| since.as_secs())
}

/// Records this start and decides whether it is a safe one: asked for, or
/// after failed starts in a row.
pub fn begin(asked: bool) -> bool {
    let path = journal();
    let now = now();
    let starts = safe_mode::recent(
        &safe_mode::read(&std::fs::read_to_string(&path).unwrap_or_default()),
        now,
    );
    let safe = asked || safe_mode::needed(&starts, now);
    let mut next = starts;
    next.push(now);
    let _ = std::fs::write(&path, safe_mode::write(&next));
    ON.store(safe, Ordering::Relaxed);
    if safe {
        muelle_shell::log::line(if asked {
            "modo seguro: pedido al iniciar; los extras quedan apagados"
        } else {
            "modo seguro: el dock falló varias veces seguidas al iniciar; los extras quedan apagados"
        });
        let _ = std::thread::Builder::new()
            .name("muelle-safe-mode".into())
            .spawn(notice);
    }
    // Forget the start after a minute running, off the UI thread.
    let _ = std::thread::Builder::new()
        .name("muelle-stable".into())
        .spawn(|| {
            std::thread::sleep(Duration::from_secs(safe_mode::STABLE_SECS));
            forget();
        });
    safe
}

/// The dock ran long enough, or closed normally: its start was no failure.
pub fn forget() {
    let _ = std::fs::remove_file(journal());
}

/// Whether this run is in safe mode.
#[must_use]
pub fn on() -> bool {
    ON.load(Ordering::Relaxed)
}

/// The settings the dock runs with: the saved ones, or their safe-mode
/// version while in safe mode.
#[must_use]
pub fn effective(config: Config) -> Config {
    if on() { config.safe_mode() } else { config }
}

/// Tells the user, without blocking the dock.
fn notice() {
    use windows::{
        Win32::UI::WindowsAndMessaging::{MB_ICONINFORMATION, MB_OK, MessageBoxW},
        core::{HSTRING, w},
    };
    let text = HSTRING::from(
        "Muelle started in safe mode: the dock and menu bar work, and the extras \
         (macOS style, Launchpad, Spotlight, hot corners, app switcher, system \
         monitor, weather and the rest) are off for now. Your settings are kept; \
         Muelle uses them again the next time it starts.",
    );
    // SAFETY: A message box with no owner, on this thread of its own.
    unsafe {
        MessageBoxW(None, &text, w!("Muelle"), MB_OK | MB_ICONINFORMATION);
    }
}
