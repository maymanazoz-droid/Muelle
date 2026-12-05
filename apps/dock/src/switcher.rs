//! The macOS app switcher on Alt+Tab: a row of app icons, most recently
//! used first, over the middle of the screen. A low-level keyboard hook,
//! on its own thread and only while the option (or Quick Look) is on,
//! takes Alt+Tab from Windows; the sheet lives only while Alt is held. The
//! same hook gives Space in File Explorer's file list to Quick Look.

use std::{
    sync::{
        Mutex,
        atomic::{AtomicBool, AtomicI32, AtomicIsize, Ordering},
    },
    thread::JoinHandle,
    time::Duration,
};

use anyhow::Result;
use muelle_core::switcher::{self, Action, Key, Keys};
use muelle_shell::{icon_cache::IconCache, icons::IconImage, launcher, tracker::WindowTracker};
use windows::{
    UI::Composition::VisualCollection,
    Win32::{
        Foundation::{HWND, LPARAM, LRESULT, WPARAM},
        System::Threading::GetCurrentThreadId,
        UI::{
            Input::KeyboardAndMouse::{
                GetAsyncKeyState, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBD_EVENT_FLAGS, KEYBDINPUT,
                KEYEVENTF_KEYUP, SendInput, VIRTUAL_KEY, VK_CONTROL, VK_ESCAPE, VK_LEFT, VK_LMENU,
                VK_LWIN, VK_MENU, VK_RIGHT, VK_RMENU, VK_RWIN, VK_SHIFT, VK_SPACE, VK_TAB,
            },
            WindowsAndMessaging::{
                CallNextHookEx, GetMessageW, HHOOK, KBDLLHOOKSTRUCT, LLKHF_ALTDOWN, LLKHF_INJECTED,
                MSG, PostMessageW, PostThreadMessageW, SetWindowsHookExW, UnhookWindowsHookEx,
                WH_KEYBOARD_LL, WM_APP, WM_KEYDOWN, WM_KEYUP, WM_QUIT, WM_SYSKEYDOWN, WM_SYSKEYUP,
            },
        },
    },
    core::Interface,
};

use crate::{
    sheet::{self, Context, Reply, Sheet},
    tokens,
};

/// Posted to the dock's window: show the switcher (`w` is 1 going back).
pub const OPEN: u32 = WM_APP + 63;
/// Posted to the dock's window: Space in Explorer's list, whose window is
/// `w`, asks for Quick Look.
pub const QUICK_LOOK: u32 = WM_APP + 67;
/// Posted to the switcher's window.
const STEP: u32 = WM_APP + 64;
const COMMIT: u32 = WM_APP + 65;
const CANCEL: u32 = WM_APP + 66;

const ICON: f32 = 64.0;
const GAP: f32 = 14.0;
const PAD: f32 = 16.0;
const NAME: f32 = 22.0;
/// An unassigned virtual key, sent so that releasing Alt does not open the
/// menu of the app in front: Windows sees Alt used with another key.
const QUIET_KEY: VIRTUAL_KEY = VIRTUAL_KEY(0xE8);

/// The dock's window, for the hook to post to.
static DOCK: AtomicIsize = AtomicIsize::new(0);
/// The switcher's window while it shows.
static SHEET: AtomicIsize = AtomicIsize::new(0);
/// Set by the hook when it asks for a switcher, cleared when that switcher
/// closes or cannot open: while it is clear, the hook's state is stale.
static PENDING: AtomicBool = AtomicBool::new(false);
/// Steps and a release that came before the switcher's window existed.
static EARLY_STEPS: AtomicI32 = AtomicI32::new(0);
static EARLY_COMMIT: AtomicBool = AtomicBool::new(false);
static EARLY_CANCEL: AtomicBool = AtomicBool::new(false);

/// What the hook takes: Alt+Tab, Space in Explorer, or both.
static SWITCHING: AtomicBool = AtomicBool::new(false);
static LOOKING: AtomicBool = AtomicBool::new(false);

static RUNNING: Mutex<Option<(u32, JoinHandle<()>)>> = Mutex::new(None);

/// Starts or stops the hook to match the app switcher's and Quick Look's
/// options: it runs while either is on.
pub fn sync(window: HWND, switcher: bool, quick_look: bool) {
    DOCK.store(window.0 as isize, Ordering::Relaxed);
    SWITCHING.store(switcher, Ordering::Relaxed);
    LOOKING.store(quick_look, Ordering::Relaxed);
    let on = switcher || quick_look;
    let mut running = RUNNING
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    if !on && let Some((thread, handle)) = running.take() {
        // SAFETY: Asks the hook's own thread to leave its loop.
        unsafe {
            let _ = PostThreadMessageW(thread, WM_QUIT, WPARAM(0), LPARAM(0));
        }
        let _ = handle.join();
    }
    if on && running.is_none() {
        *running = start();
    }
}

/// The switcher asked for could not show (another surface is open).
pub fn abandon() {
    PENDING.store(false, Ordering::Relaxed);
}

fn start() -> Option<(u32, JoinHandle<()>)> {
    let (ready_tx, ready_rx) = std::sync::mpsc::channel();
    let handle = std::thread::Builder::new()
        .name("muelle-keys".into())
        .spawn(move || {
            // SAFETY: Reads this thread's id.
            let thread = unsafe { GetCurrentThreadId() };
            // SAFETY: A hook procedure of this module, removed below on this
            // same thread, which pumps messages as low-level hooks require.
            let Ok(hook) =
                (unsafe { SetWindowsHookExW(WH_KEYBOARD_LL, Some(keyboard_hook), None, 0) })
            else {
                let _ = ready_tx.send(None);
                return;
            };
            let _ = ready_tx.send(Some(thread));
            let mut msg = MSG::default();
            // SAFETY: Standard message retrieval until WM_QUIT.
            while unsafe { GetMessageW(&mut msg, None, 0, 0) }.0 > 0 {}
            // SAFETY: The hook installed above.
            unsafe {
                let _ = UnhookWindowsHookEx(hook);
            }
        })
        .ok()?;
    match ready_rx.recv_timeout(Duration::from_secs(2)) {
        Ok(Some(thread)) => Some((thread, handle)),
        _ => {
            muelle_shell::log::line("selector de apps: no se pudo instalar el gancho del teclado");
            None
        }
    }
}

thread_local! {
    static KEYS: std::cell::Cell<Keys> = const { std::cell::Cell::new(Keys::new()) };
    /// When a character was last typed (the event's tick), and whether
    /// Space is held after opening Quick Look (its repeats are swallowed).
    static TYPED: std::cell::Cell<Option<u32>> = const { std::cell::Cell::new(None) };
    static SPACE_HELD: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

fn held(key: VIRTUAL_KEY) -> bool {
    // SAFETY: Reads the key's state.
    unsafe { GetAsyncKeyState(i32::from(key.0)) < 0 }
}

/// Whether the hook takes this key for Quick Look: a plain Space in
/// Explorer's file list (not while a name is typed to jump to it), and the
/// repeats and release of that Space.
fn quick_look_key(event: &KBDLLHOOKSTRUCT, message: u32) -> bool {
    let key = VIRTUAL_KEY(event.vkCode as u16);
    let down = message == WM_KEYDOWN || message == WM_SYSKEYDOWN;
    if event.flags.0 & LLKHF_INJECTED.0 != 0 {
        return false;
    }
    if key != VK_SPACE {
        // Letters, digits and punctuation: Explorer's type-to-find.
        if down && matches!(event.vkCode, 0x30..=0x5A | 0xBA..=0xE2) {
            TYPED.with(|typed| typed.set(Some(event.time)));
        }
        return false;
    }
    if !down {
        return SPACE_HELD.with(|space| space.replace(false));
    }
    if SPACE_HELD.with(std::cell::Cell::get) {
        return true;
    }
    let modified = event.flags.0 & LLKHF_ALTDOWN.0 != 0
        || [VK_CONTROL, VK_SHIFT, VK_LWIN, VK_RWIN]
            .into_iter()
            .any(held);
    if modified
        || !muelle_core::quick_look::space_opens(TYPED.with(std::cell::Cell::get), event.time)
    {
        return false;
    }
    let Some(explorer) = muelle_shell::quick_look::explorer_list_focused() else {
        return false;
    };
    SPACE_HELD.with(|space| space.set(true));
    // SAFETY: Posting to a window that may have closed fails harmlessly.
    unsafe {
        let _ = PostMessageW(
            Some(HWND(DOCK.load(Ordering::Relaxed) as *mut _)),
            QUICK_LOOK,
            WPARAM(explorer as usize),
            LPARAM(0),
        );
    }
    true
}

fn key_for(event: &KBDLLHOOKSTRUCT, message: u32) -> Key {
    let key = VIRTUAL_KEY(event.vkCode as u16);
    let down = message == WM_KEYDOWN || message == WM_SYSKEYDOWN;
    let up = message == WM_KEYUP || message == WM_SYSKEYUP;
    if up && (key == VK_MENU || key == VK_LMENU || key == VK_RMENU) {
        return Key::AltUp;
    }
    if !down || event.flags.0 & LLKHF_INJECTED.0 != 0 {
        return Key::Other;
    }
    match key {
        VK_TAB => Key::Tab {
            alt: event.flags.0 & LLKHF_ALTDOWN.0 != 0,
            back: held(VK_SHIFT),
        },
        VK_ESCAPE => Key::Escape,
        VK_LEFT => Key::Left,
        VK_RIGHT => Key::Right,
        _ => Key::Other,
    }
}

unsafe extern "system" fn keyboard_hook(code: i32, w: WPARAM, l: LPARAM) -> LRESULT {
    if code >= 0 {
        // SAFETY: For WH_KEYBOARD_LL, `l` points to a KBDLLHOOKSTRUCT.
        let event = unsafe { &*(l.0 as *const KBDLLHOOKSTRUCT) };
        if LOOKING.load(Ordering::Relaxed) && quick_look_key(event, w.0 as u32) {
            return LRESULT(1);
        }
        if !SWITCHING.load(Ordering::Relaxed) {
            // SAFETY: Passes the event on, as every hook must.
            return unsafe { CallNextHookEx(Some(HHOOK::default()), code, w, l) };
        }
        let key = key_for(event, w.0 as u32);
        let mut keys = KEYS.with(std::cell::Cell::get);
        if keys.active() && !PENDING.load(Ordering::Relaxed) {
            keys.reset();
        }
        let action = keys.press(key);
        KEYS.with(|cell| cell.set(keys));
        act(action);
        if action.swallows() {
            return LRESULT(1);
        }
    }
    // SAFETY: Passes the event on, as every hook must.
    unsafe { CallNextHookEx(Some(HHOOK::default()), code, w, l) }
}

fn act(action: Action) {
    let post = |window: isize, message: u32, w: usize| {
        // SAFETY: Posting to a window that may have closed fails harmlessly.
        unsafe {
            let _ = PostMessageW(Some(HWND(window as *mut _)), message, WPARAM(w), LPARAM(0));
        }
    };
    let sheet = SHEET.load(Ordering::Relaxed);
    match action {
        Action::Pass => {}
        Action::Open { back } => {
            PENDING.store(true, Ordering::Relaxed);
            EARLY_STEPS.store(0, Ordering::Relaxed);
            EARLY_COMMIT.store(false, Ordering::Relaxed);
            EARLY_CANCEL.store(false, Ordering::Relaxed);
            quiet_alt();
            post(DOCK.load(Ordering::Relaxed), OPEN, usize::from(back));
        }
        Action::Step(delta) if sheet != 0 => post(sheet, STEP, delta as isize as usize),
        Action::Step(delta) => {
            EARLY_STEPS.fetch_add(delta, Ordering::Relaxed);
        }
        Action::Commit if sheet != 0 => post(sheet, COMMIT, 0),
        Action::Commit => EARLY_COMMIT.store(true, Ordering::Relaxed),
        Action::Cancel if sheet != 0 => post(sheet, CANCEL, 0),
        Action::Cancel => EARLY_CANCEL.store(true, Ordering::Relaxed),
    }
}

/// Presses and releases an unassigned key while Alt is held.
fn quiet_alt() {
    let input = |flags: KEYBD_EVENT_FLAGS| INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: QUIET_KEY,
                dwFlags: flags,
                ..Default::default()
            },
        },
    };
    let inputs = [input(KEYBD_EVENT_FLAGS(0)), input(KEYEVENTF_KEYUP)];
    // SAFETY: Two well-formed keyboard inputs.
    unsafe {
        SendInput(&inputs, size_of::<INPUT>() as i32);
    }
}

/* ------------------------------------------------------------- The sheet */

struct Entry {
    name: String,
    windows: Vec<isize>,
    icon: Option<IconImage>,
}

pub struct Switcher {
    apps: Vec<Entry>,
    chosen: usize,
    switched: bool,
}

impl Switcher {
    #[must_use]
    pub fn new(back: bool) -> Self {
        // Windows lists windows front to back.
        let listed = WindowTracker::default().list();
        let windows: Vec<(isize, &str)> = listed
            .iter()
            .map(|window| (window.hwnd, window.app_id.as_str()))
            .collect();
        let cache = IconCache::default();
        let side = 128;
        let apps: Vec<Entry> = switcher::apps(&windows)
            .into_iter()
            .map(|(id, windows)| {
                let visual = cache.get(&id, side).ok();
                Entry {
                    name: visual
                        .as_ref()
                        .map_or_else(|| id.clone(), |visual| visual.name.clone()),
                    icon: visual.map(|visual| visual.icon),
                    windows,
                }
            })
            .collect();
        let chosen = switcher::first(apps.len(), back);
        Self {
            apps,
            chosen,
            switched: false,
        }
    }

    /// No app has a window: nothing to switch to.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.apps.is_empty()
    }

    fn icon_side(&self, cx: &Context) -> f32 {
        // Many apps shrink the icons so that the row fits the screen.
        let screen = (cx.screen.right - cx.screen.left) as f32 - cx.px(80.0);
        let count = self.apps.len().max(1) as f32;
        let wanted = cx.px(ICON);
        let fits = (screen - cx.px(2.0 * PAD) - (count - 1.0) * cx.px(GAP)) / count;
        wanted.min(fits).max(cx.px(24.0))
    }

    fn step(&mut self, delta: i32) -> Reply {
        self.chosen = switcher::step(self.chosen, self.apps.len(), delta);
        Reply::Redraw
    }

    fn commit(&mut self) -> Reply {
        if let Some(app) = self.apps.get(self.chosen) {
            launcher::activate(&app.windows);
            self.switched = true;
        }
        Reply::Close
    }
}

impl Drop for Switcher {
    fn drop(&mut self) {
        SHEET.store(0, Ordering::Relaxed);
        PENDING.store(false, Ordering::Relaxed);
    }
}

impl Sheet for Switcher {
    fn size(&mut self, cx: &Context) -> (f32, f32) {
        let side = self.icon_side(cx);
        let count = self.apps.len().max(1) as f32;
        (
            cx.px(2.0 * PAD) + count * side + (count - 1.0) * cx.px(GAP),
            cx.px(2.0 * PAD + NAME) + side,
        )
    }

    fn glass_radius(&self) -> Option<f32> {
        Some(22.0)
    }

    fn opened(&mut self, hwnd: HWND) {
        SHEET.store(hwnd.0 as isize, Ordering::Relaxed);
        let early = EARLY_STEPS.swap(0, Ordering::Relaxed);
        if early != 0 {
            self.chosen = switcher::step(self.chosen, self.apps.len(), early);
        }
        let message = if EARLY_CANCEL.swap(false, Ordering::Relaxed) {
            Some(CANCEL)
        } else if EARLY_COMMIT.swap(false, Ordering::Relaxed) {
            Some(COMMIT)
        } else {
            None
        };
        if let Some(message) = message {
            // SAFETY: Our own window; handled by the sheet's loop.
            unsafe {
                let _ = PostMessageW(Some(hwnd), message, WPARAM(0), LPARAM(0));
            }
        }
    }

    fn build(&mut self, cx: &Context, layers: &VisualCollection) -> Result<()> {
        let side = self.icon_side(cx);
        let pad = cx.px(PAD);
        let gap = cx.px(GAP);
        let light = cx.look.light;
        for (index, app) in self.apps.iter().enumerate() {
            let x = pad + index as f32 * (side + gap);
            if index == self.chosen {
                let grow = cx.px(6.0);
                sheet::rounded(
                    cx,
                    layers,
                    (x - grow, pad - grow, side + 2.0 * grow, side + 2.0 * grow),
                    cx.px(14.0),
                    if light {
                        tokens::rgba(0, 0, 0, 38)
                    } else {
                        tokens::rgba(255, 255, 255, 46)
                    },
                )?;
            }
            if let Some(icon) = &app.icon
                && let Ok(brush) =
                    cx.gfx
                        .app_icon_brush(icon, side as u32, light, tokens::icon_plates())
            {
                sheet::place(cx, layers, &brush.cast()?, (x, pad, side, side))?;
            }
        }
        if let Some(app) = self.apps.get(self.chosen) {
            let name: String = app.name.chars().take(40).collect();
            let brush = cx.text_ink(&name, tokens::font::BODY, false, cx.ink())?;
            let width = self.size(cx).0;
            let center = pad + self.chosen as f32 * (side + gap) + side / 2.0;
            let x = (center - brush.width / 2.0).clamp(
                cx.px(8.0),
                (width - brush.width - cx.px(8.0)).max(cx.px(8.0)),
            );
            sheet::label(cx, layers, &brush, x, pad + side + cx.px(8.0))?;
        }
        Ok(())
    }

    fn message(&mut self, _cx: &Context, message: u32, w: usize) -> Reply {
        match message {
            STEP => self.step(w as isize as i32),
            COMMIT => self.commit(),
            CANCEL => Reply::Close,
            _ => Reply::Nothing,
        }
    }

    fn pointer_move(&mut self, cx: &Context, x: f32, _y: f32, _pressed: bool) -> Reply {
        let side = self.icon_side(cx);
        let slot = (x - cx.px(PAD)) / (side + cx.px(GAP));
        if slot >= 0.0 && (slot as usize) < self.apps.len() && slot as usize != self.chosen {
            self.chosen = slot as usize;
            return Reply::Redraw;
        }
        Reply::Nothing
    }

    fn pointer_up(&mut self, _cx: &Context, _x: f32, _y: f32) -> Reply {
        self.commit()
    }

    fn key(&mut self, _cx: &Context, key: u16) -> Reply {
        match VIRTUAL_KEY(key) {
            VK_ESCAPE => Reply::Close,
            VK_LEFT => self.step(-1),
            VK_RIGHT => self.step(1),
            _ => Reply::Nothing,
        }
    }

    fn restores_focus(&self) -> bool {
        !self.switched
    }
}
