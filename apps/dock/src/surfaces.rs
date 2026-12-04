//! Opens Muelle's own surfaces from wherever they are asked for: the dock's
//! Launchpad button, the menu bar's status items and clock, hot corners and
//! the Spotlight shortcut. Each runs outside the app borrow (it has a modal
//! loop) and is destroyed when it closes.

use windows::Win32::{Foundation::POINT, UI::WindowsAndMessaging::GetCursorPos};

use crate::{
    appearance,
    launchpad::Launchpad,
    sheet::{self, Placement},
};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Surface {
    Launchpad,
    Spotlight,
    /// Panels hanging under a menu bar item, at this point.
    ControlCenter(POINT),
    Battery(POINT),
    Network(POINT),
    Calendar(POINT),
}

fn cursor() -> POINT {
    let mut point = POINT::default();
    // SAFETY: Writes the pointer position into a local.
    let _ = unsafe { GetCursorPos(&mut point) };
    point
}

/// Shows `surface`; when a surface already shows, closes it instead (a
/// second click on what opened it).
pub fn show(surface: Surface) {
    if sheet::is_open() {
        sheet::request_close();
        return;
    }
    let Some((gfx, owner)) = crate::app::surface_host() else {
        return;
    };
    let result = match surface {
        Surface::Launchpad => {
            let mut launchpad = Launchpad::new();
            sheet::run(
                &gfx,
                owner,
                &mut launchpad,
                Placement::FullScreen(cursor()),
                appearance::current(),
            )
        }
        // Not drawn yet: Windows' own flyouts stand in.
        Surface::Spotlight => {
            muelle_shell::launcher::open_search();
            Ok(())
        }
        Surface::ControlCenter(_) => {
            muelle_shell::launcher::open_quick_settings();
            Ok(())
        }
        Surface::Battery(_) => {
            muelle_shell::launcher::open_power_settings();
            Ok(())
        }
        Surface::Network(_) => {
            muelle_shell::launcher::open_network_list();
            Ok(())
        }
        Surface::Calendar(_) => {
            muelle_shell::launcher::open_notifications();
            Ok(())
        }
    };
    if let Err(error) = result {
        muelle_shell::log::line(&format!("superficie {surface:?}: {error:#}"));
    }
}
