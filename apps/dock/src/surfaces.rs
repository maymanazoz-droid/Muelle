//! Opens Muelle's own surfaces from wherever they are asked for: the dock's
//! Launchpad button, the menu bar's status items and clock, hot corners and
//! the Spotlight shortcut. Each runs outside the app borrow (it has a modal
//! loop) and is destroyed when it closes.

use std::sync::Mutex;

use windows::Win32::{Foundation::POINT, UI::WindowsAndMessaging::GetCursorPos};

use crate::{
    appearance,
    desktops_panel::DesktopsPanel,
    empty_trash::EmptyTrash,
    launchpad::Launchpad,
    monitor_panel::MonitorPanel,
    panels::{BatteryPanel, CalendarPanel, ControlCenter, NetworkPanel},
    quick_look::QuickLook,
    sheet::{self, Placement, Sheet},
    spotlight::Spotlight,
    switcher::Switcher,
    tray_overflow::TrayOverflow,
};

/// A surface to open as soon as the current one has closed: a Control
/// Center tile that opens its own panel, or a panel that reopens itself at
/// a new size.
static NEXT: Mutex<Option<Surface>> = Mutex::new(None);

/// Opens `surface` once the sheet now showing has closed.
pub fn chain(surface: Surface) {
    if let Ok(mut next) = NEXT.lock() {
        *next = Some(surface);
    }
}

fn take_next() -> Option<Surface> {
    NEXT.lock().ok().and_then(|mut next| next.take())
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Surface {
    Launchpad,
    Spotlight,
    /// Panels hanging under a menu bar item, at this point.
    ControlCenter(POINT),
    Battery(POINT),
    Network(POINT),
    Calendar(POINT),
    /// The system monitor's graphs and busiest programs.
    Monitor(POINT),
    /// The virtual desktops.
    Desktops(POINT),
    /// The app switcher, held open by Alt; `true` starts going back.
    Switcher(bool),
    /// Quick Look of what is selected in this Explorer window.
    QuickLook(isize),
    /// "Are you sure you want to permanently erase the items in the
    /// Trash?"
    EmptyTrash,
    /// The hidden notification icons, under the menu bar's chevron.
    TrayOverflow(POINT),
}

/// Posted to the dock's window by `muelle.exe --open <name>`: open the
/// surface `from_code(w)`.
pub const OPEN: u32 = windows::Win32::UI::WindowsAndMessaging::WM_APP + 71;

/// The surfaces `--open` knows, by name and code.
const NAMED: [(&str, usize); 5] = [
    ("launchpad", 1),
    ("spotlight", 2),
    ("control-center", 3),
    ("empty-trash", 4),
    ("tray-overflow", 5),
];

/// The code of a surface's name, for `--open`.
#[must_use]
pub fn code_of(name: &str) -> Option<usize> {
    NAMED
        .iter()
        .find(|(known, _)| known.eq_ignore_ascii_case(name))
        .map(|(_, code)| *code)
}

/// The surface a `--open` code asks for.
#[must_use]
pub fn from_code(code: usize) -> Option<Surface> {
    match code {
        1 => Some(Surface::Launchpad),
        2 => Some(Surface::Spotlight),
        3 => Some(Surface::ControlCenter(cursor())),
        4 => Some(Surface::EmptyTrash),
        5 => Some(Surface::TrayOverflow(cursor())),
        _ => None,
    }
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
        if let Surface::Switcher(_) = surface {
            // Alt+Tab over another surface leaves that surface alone.
            crate::switcher::abandon();
        } else {
            sheet::request_close();
        }
        return;
    }
    let Some((gfx, owner)) = crate::app::surface_host() else {
        return;
    };
    let mut surface = surface;
    loop {
        if let Err(error) = open(&gfx, owner, surface) {
            muelle_shell::log::line(&format!("superficie {surface:?}: {error:#}"));
            return;
        }
        match take_next() {
            Some(next) => surface = next,
            None => return,
        }
    }
}

fn open(
    gfx: &crate::gfx::Gfx,
    owner: windows::Win32::Foundation::HWND,
    surface: Surface,
) -> anyhow::Result<()> {
    let look = appearance::current();
    let mut panel: Box<dyn Sheet> = match surface {
        Surface::Launchpad => {
            let mut launchpad = Launchpad::new();
            let shown = sheet::run(
                gfx,
                owner,
                &mut launchpad,
                Placement::FullScreen(cursor()),
                look,
            );
            launchpad.finish();
            return shown;
        }
        Surface::Spotlight => {
            let mut spotlight = Spotlight::new();
            let placement = Placement::Centered {
                anchor: cursor(),
                top: 0.22,
            };
            return sheet::run(gfx, owner, &mut spotlight, placement, look);
        }
        Surface::Switcher(back) => {
            let mut switcher = Switcher::new(back);
            if switcher.is_empty() {
                return Ok(());
            }
            let placement = Placement::Centered {
                anchor: cursor(),
                top: 0.42,
            };
            return sheet::run(gfx, owner, &mut switcher, placement, look);
        }
        Surface::QuickLook(explorer) => {
            let Some(mut quick_look) = QuickLook::new(explorer) else {
                return Ok(());
            };
            let placement = Placement::Centered {
                anchor: crate::quick_look::anchor(explorer).unwrap_or_else(cursor),
                top: 0.12,
            };
            return sheet::run(gfx, owner, &mut quick_look, placement, look);
        }
        Surface::EmptyTrash => {
            let mut question = EmptyTrash::new(muelle_shell::recycle_bin::item_count());
            let placement = Placement::Centered {
                anchor: cursor(),
                top: 0.3,
            };
            sheet::run(gfx, owner, &mut question, placement, look)?;
            if question.confirmed() {
                crate::app::empty_trash_now();
            }
            return Ok(());
        }
        Surface::ControlCenter(anchor) => Box::new(ControlCenter::new(anchor)),
        Surface::Battery(_) => Box::new(BatteryPanel::new()),
        Surface::Network(_) => Box::new(NetworkPanel::new()),
        Surface::Calendar(_) => Box::new(CalendarPanel::new()),
        Surface::Monitor(_) => Box::new(MonitorPanel::new()),
        Surface::Desktops(_) => Box::new(DesktopsPanel::new()),
        Surface::TrayOverflow(_) => Box::new(TrayOverflow::new(
            &crate::app::tray_snapshot().unwrap_or_default(),
        )),
    };
    let anchor = match surface {
        Surface::ControlCenter(point)
        | Surface::Battery(point)
        | Surface::Network(point)
        | Surface::Calendar(point)
        | Surface::Monitor(point)
        | Surface::Desktops(point)
        | Surface::TrayOverflow(point) => point,
        Surface::Launchpad
        | Surface::Spotlight
        | Surface::Switcher(_)
        | Surface::QuickLook(_)
        | Surface::EmptyTrash => cursor(),
    };
    sheet::run(gfx, owner, panel.as_mut(), Placement::Below(anchor), look)
}
