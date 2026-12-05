//! System-wide ways in: Spotlight's keyboard shortcut and hot corners.
//!
//! The shortcut is a `RegisterHotKey` on the dock's window. Hot corners are
//! a low-level mouse hook on a thread of their own, which exists only while
//! a corner has an action: it does no work between pointer moves, and a move
//! costs a comparison against the cached display bounds. A corner that is
//! reached starts a one-shot timer; if the pointer is still there when it
//! fires, the corner is posted to the dock's window, which acts on it.

use std::{
    sync::{
        Mutex,
        atomic::{AtomicIsize, Ordering},
    },
    thread::JoinHandle,
    time::{Duration, Instant},
};

use muelle_config::{Config, HotCornerAction, HotCorners};
use muelle_core::{
    corners::{self, Corner, Dwell},
    hotkey,
};
use windows::Win32::{
    Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM},
    System::Threading::GetCurrentThreadId,
    UI::{
        Input::KeyboardAndMouse::{
            HOT_KEY_MODIFIERS, MOD_NOREPEAT, RegisterHotKey, UnregisterHotKey,
        },
        WindowsAndMessaging::{
            CallNextHookEx, DefWindowProcW, GetMessageW, HHOOK, KillTimer, MSG, MSLLHOOKSTRUCT,
            PostMessageW, PostThreadMessageW, SC_MONITORPOWER, SetTimer, SetWindowsHookExW,
            UnhookWindowsHookEx, WH_MOUSE_LL, WM_APP, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE,
            WM_QUIT, WM_RBUTTONDOWN, WM_RBUTTONUP, WM_SYSCOMMAND, WM_TIMER,
        },
    },
};

use crate::surfaces::Surface;

/// `SC_SCREENSAVE`, which the windows crate does not export.
const SC_SCREENSAVE: u32 = 0xF140;

/// `WM_HOTKEY`'s id for Spotlight.
pub const SPOTLIGHT_HOTKEY: usize = 0x4D53;
/// Posted to the dock's window when a corner fires; `wParam` is the corner
/// (see [`corner_from`]).
pub const CORNER_FIRED: u32 = WM_APP + 61;
/// The hook thread's own message: the pointer entered a corner.
const ENTERED: u32 = WM_APP + 62;

/// What is registered now, so that unchanged settings change nothing.
static STATE: Mutex<Option<State>> = Mutex::new(None);

struct State {
    hotkey: Option<String>,
    corners: Option<(u32, JoinHandle<()>)>,
    corner_delay: u32,
}

/// Registers the shortcut and starts or stops hot corners to match
/// `config`. Called when the dock starts and when its settings change.
pub fn sync(window: HWND, config: &Config) {
    crate::switcher::sync(window, config.app_switcher, config.quick_look);
    let mut guard = STATE
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let state = guard.get_or_insert(State {
        hotkey: None,
        corners: None,
        corner_delay: 0,
    });

    let wanted = config.spotlight.then(|| config.spotlight_hotkey.clone());
    if wanted != state.hotkey {
        // SAFETY: Our own window; unregistering an id never registered fails
        // harmlessly.
        unsafe {
            let _ = UnregisterHotKey(Some(window), SPOTLIGHT_HOTKEY as i32);
        }
        state.hotkey = None;
        if let Some(text) = wanted {
            let parsed = hotkey::parse(&text).or_else(|| hotkey::parse("Alt+Space"));
            if let Some(parsed) = parsed {
                // SAFETY: Registers a shortcut for our own window.
                let result = unsafe {
                    RegisterHotKey(
                        Some(window),
                        SPOTLIGHT_HOTKEY as i32,
                        HOT_KEY_MODIFIERS(parsed.modifiers) | MOD_NOREPEAT,
                        parsed.key,
                    )
                };
                match result {
                    Ok(()) => state.hotkey = Some(text),
                    Err(error) => muelle_shell::log::line(&format!(
                        "spotlight: el atajo {text} ya está en uso: {error}"
                    )),
                }
            }
        }
    }

    let corners_wanted = wants_corners(&config.hot_corners);
    let delay = config.hot_corners.delay_ms.clamp(0, 5_000);
    let running = state.corners.is_some();
    if running
        && (!corners_wanted || delay != state.corner_delay)
        && let Some((thread, handle)) = state.corners.take()
    {
        // SAFETY: Asks the hook thread's loop to end.
        unsafe {
            let _ = PostThreadMessageW(thread, WM_QUIT, WPARAM(0), LPARAM(0));
        }
        let _ = handle.join();
    }
    if corners_wanted && state.corners.is_none() {
        state.corners = start_corners(window, delay);
        state.corner_delay = delay;
    }
}

fn wants_corners(corners: &HotCorners) -> bool {
    corners.enabled
        && [
            corners.top_left,
            corners.top_right,
            corners.bottom_left,
            corners.bottom_right,
        ]
        .iter()
        .any(|action| *action != HotCornerAction::None)
}

/// The action configured for `corner`.
#[must_use]
pub fn action_for(corners: &HotCorners, corner: Corner) -> HotCornerAction {
    match corner {
        Corner::TopLeft => corners.top_left,
        Corner::TopRight => corners.top_right,
        Corner::BottomLeft => corners.bottom_left,
        Corner::BottomRight => corners.bottom_right,
    }
}

const fn corner_index(corner: Corner) -> usize {
    match corner {
        Corner::TopLeft => 0,
        Corner::TopRight => 1,
        Corner::BottomLeft => 2,
        Corner::BottomRight => 3,
    }
}

/// The corner `CORNER_FIRED` carries.
#[must_use]
pub const fn corner_from(index: usize) -> Option<Corner> {
    match index {
        0 => Some(Corner::TopLeft),
        1 => Some(Corner::TopRight),
        2 => Some(Corner::BottomLeft),
        3 => Some(Corner::BottomRight),
        _ => None,
    }
}

/// Does what `action` asks. Surfaces are returned to be opened outside the
/// app borrow; everything else happens here.
pub fn perform(window: HWND, action: HotCornerAction) -> Option<Surface> {
    match action {
        HotCornerAction::MissionControl => muelle_shell::launcher::open_task_view(),
        HotCornerAction::ShowDesktop => muelle_shell::launcher::show_desktop(),
        HotCornerAction::Launchpad => return Some(Surface::Launchpad),
        HotCornerAction::ControlCenter => return Some(Surface::ControlCenter(top_right())),
        HotCornerAction::Notifications => muelle_shell::launcher::open_notifications(),
        HotCornerAction::LockScreen => {
            // SAFETY: The documented way to lock the session.
            let _ = unsafe { windows::Win32::System::Shutdown::LockWorkStation() };
        }
        // SAFETY: The system command is handled by Windows' default
        // procedure for our own window.
        HotCornerAction::DisplaySleep => unsafe {
            DefWindowProcW(
                window,
                WM_SYSCOMMAND,
                WPARAM(SC_MONITORPOWER as usize),
                LPARAM(2),
            );
        },
        // SAFETY: As above.
        HotCornerAction::ScreenSaver => unsafe {
            DefWindowProcW(
                window,
                WM_SYSCOMMAND,
                WPARAM(SC_SCREENSAVE as usize),
                LPARAM(0),
            );
        },
        HotCornerAction::None => {}
    }
    None
}

/// Where Control Center hangs when a corner opens it: under the right end
/// of the menu bar on the display with the pointer.
fn top_right() -> POINT {
    let mut point = POINT::default();
    // SAFETY: Writes into a local.
    let _ = unsafe { windows::Win32::UI::WindowsAndMessaging::GetCursorPos(&mut point) };
    let Some(monitor) = muelle_shell::system::monitor_at(point) else {
        return point;
    };
    POINT {
        x: monitor.screen.right - (170.0 * monitor.scale) as i32,
        y: monitor.screen.top + (28.0 * monitor.scale) as i32,
    }
}

/* -------------------------------------------------- The hook's thread */

/// The dock's window, for the hook thread to post to.
static TARGET_WINDOW: AtomicIsize = AtomicIsize::new(0);

/// State only the hook thread touches.
struct Hook {
    thread: u32,
    delay: Duration,
    dwell: Dwell,
    screens: Vec<corners::Screen>,
    screens_read: Instant,
    buttons: u8,
}

thread_local! {
    static HOOK: std::cell::RefCell<Option<Hook>> = const { std::cell::RefCell::new(None) };
}

fn start_corners(window: HWND, delay_ms: u32) -> Option<(u32, JoinHandle<()>)> {
    TARGET_WINDOW.store(window.0 as isize, Ordering::Relaxed);
    let (ready_tx, ready_rx) = std::sync::mpsc::channel();
    let handle = std::thread::Builder::new()
        .name("muelle-hot-corners".into())
        .spawn(move || run_corners(delay_ms, &ready_tx))
        .ok()?;
    match ready_rx.recv_timeout(Duration::from_secs(2)) {
        Ok(Some(thread)) => Some((thread, handle)),
        _ => {
            muelle_shell::log::line("esquinas activas: no se pudo instalar el gancho del ratón");
            None
        }
    }
}

fn run_corners(delay_ms: u32, ready: &std::sync::mpsc::Sender<Option<u32>>) {
    // SAFETY: Reads this thread's id.
    let thread = unsafe { GetCurrentThreadId() };
    HOOK.with(|hook| {
        *hook.borrow_mut() = Some(Hook {
            thread,
            delay: Duration::from_millis(u64::from(delay_ms)),
            dwell: Dwell::default(),
            screens: read_screens(),
            screens_read: Instant::now(),
            buttons: 0,
        });
    });
    // SAFETY: A low-level hook needs no module and runs on this thread,
    // which pumps messages below until WM_QUIT; it is removed before the
    // thread ends.
    let Ok(handle) = (unsafe { SetWindowsHookExW(WH_MOUSE_LL, Some(mouse_hook), None, 0) }) else {
        let _ = ready.send(None);
        return;
    };
    let _ = ready.send(Some(thread));
    let mut msg = MSG::default();
    let mut timer = 0;
    // SAFETY: A standard loop on this thread's queue.
    while unsafe { GetMessageW(&mut msg, None, 0, 0) }.0 > 0 {
        match msg.message {
            ENTERED => {
                // SAFETY: A thread timer on this thread.
                unsafe {
                    if timer != 0 {
                        let _ = KillTimer(None, timer);
                    }
                    timer = SetTimer(None, 0, msg.wParam.0 as u32, None);
                }
            }
            WM_TIMER if msg.wParam.0 == timer => {
                // SAFETY: Ends the one-shot timer.
                unsafe {
                    let _ = KillTimer(None, timer);
                }
                timer = 0;
                let fired = HOOK.with(|hook| {
                    let mut hook = hook.borrow_mut();
                    let hook = hook.as_mut()?;
                    if hook.buttons != 0 {
                        return None;
                    }
                    let delay = hook.delay;
                    hook.dwell.check(Instant::now(), delay)
                });
                if let Some(corner) = fired {
                    let window = HWND(TARGET_WINDOW.load(Ordering::Relaxed) as *mut _);
                    // SAFETY: Posting to the dock's window.
                    unsafe {
                        let _ = PostMessageW(
                            Some(window),
                            CORNER_FIRED,
                            WPARAM(corner_index(corner)),
                            LPARAM(0),
                        );
                    }
                }
            }
            _ => {}
        }
    }
    // SAFETY: The hook installed above.
    unsafe {
        let _ = UnhookWindowsHookEx(handle);
    }
    HOOK.with(|hook| hook.borrow_mut().take());
}

fn read_screens() -> Vec<corners::Screen> {
    muelle_shell::system::monitor_rects()
        .into_iter()
        .map(|rect| (rect.left, rect.top, rect.right, rect.bottom))
        .collect()
}

unsafe extern "system" fn mouse_hook(code: i32, w: WPARAM, l: LPARAM) -> LRESULT {
    if code >= 0 {
        // SAFETY: For WH_MOUSE_LL, `l` points at the event's MSLLHOOKSTRUCT.
        let event = unsafe { &*(l.0 as *const MSLLHOOKSTRUCT) };
        HOOK.with(|hook| {
            let Ok(mut hook) = hook.try_borrow_mut() else {
                return;
            };
            let Some(hook) = hook.as_mut() else {
                return;
            };
            match w.0 as u32 {
                WM_LBUTTONDOWN | WM_RBUTTONDOWN => hook.buttons = hook.buttons.saturating_add(1),
                WM_LBUTTONUP | WM_RBUTTONUP => hook.buttons = hook.buttons.saturating_sub(1),
                WM_MOUSEMOVE => {
                    // Displays change rarely; their bounds are read again
                    // at most every few seconds, only while the pointer moves.
                    if hook.screens_read.elapsed() > Duration::from_secs(5) {
                        hook.screens = read_screens();
                        hook.screens_read = Instant::now();
                    }
                    let corner = corners::corner_at(&hook.screens, event.pt.x, event.pt.y);
                    let delay = hook.delay;
                    if let Some(wait) = hook.dwell.moved(corner, Instant::now(), delay) {
                        // SAFETY: Posting to this very thread.
                        unsafe {
                            let _ = PostThreadMessageW(
                                hook.thread,
                                ENTERED,
                                WPARAM(wait.as_millis().max(1) as usize),
                                LPARAM(0),
                            );
                        }
                    }
                }
                _ => {}
            }
        });
    }
    // SAFETY: Passes the event on, as every hook must.
    unsafe { CallNextHookEx(Some(HHOOK::default()), code, w, l) }
}
