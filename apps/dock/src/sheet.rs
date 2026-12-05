//! A host for Muelle's own macOS-style surfaces: Control Center and the
//! menu bar's panels, the calendar, Launchpad and Spotlight.
//!
//! A sheet exists only while it shows: `run` creates its window, runs a
//! modal loop that keeps dispatching every other message (the dock and the
//! menu bar keep working), and destroys the window, its visuals and the
//! sheet's state when it closes. Nothing of it stays in memory afterwards.
//!
//! Appearing is one compositor animation (fade and scale from 0.96, eased
//! out, as macOS panels do); no frame loop runs on the CPU. With Windows'
//! "Animation effects" off it simply appears.

use std::{
    sync::{
        OnceLock,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};

use anyhow::Result;
use windows::{
    Foundation::TimeSpan,
    UI::{
        Color,
        Composition::{
            CompositionBrush, CompositionEasingFunction, ContainerVisual, SpriteVisual,
            VisualCollection,
        },
    },
    Win32::{
        Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM},
        System::{
            LibraryLoader::GetModuleHandleW,
            Threading::{AttachThreadInput, GetCurrentThreadId},
            WinRT::Composition::ICompositorDesktopInterop,
        },
        UI::{
            Input::KeyboardAndMouse::{
                GetFocus, ReleaseCapture, SetActiveWindow, SetCapture, SetFocus, VK_ESCAPE,
            },
            WindowsAndMessaging::{
                BringWindowToTop, CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW,
                GetForegroundWindow, GetMessageW, GetWindowThreadProcessId, IDC_ARROW, KillTimer,
                LoadCursorW, MSG, PostMessageW, PostQuitMessage, RegisterClassW, SC_KEYMENU,
                SW_SHOW, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOZORDER, SetCursor, SetForegroundWindow,
                SetTimer, SetWindowPos, ShowWindow, TranslateMessage, WA_INACTIVE, WM_ACTIVATE,
                WM_APP, WM_CANCELMODE, WM_CAPTURECHANGED, WM_CHAR, WM_KEYDOWN, WM_LBUTTONDOWN,
                WM_LBUTTONUP, WM_MOUSEHWHEEL, WM_MOUSEMOVE, WM_MOUSEWHEEL, WM_NULL, WM_RBUTTONDOWN,
                WM_RBUTTONUP, WM_SETCURSOR, WM_SYSCOMMAND, WM_SYSKEYDOWN, WM_TIMER, WNDCLASSW,
                WS_EX_NOREDIRECTIONBITMAP, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
            },
        },
    },
    core::{Interface, h, w},
};
use windows_numerics::{Vector2, Vector3};

use crate::{
    appearance::Look,
    gfx::{Gfx, Ink, LabelBrush},
    scene::Theme,
    tokens,
};

/// Where a sheet goes on the display of its anchor.
#[derive(Clone, Copy, Debug)]
pub enum Placement {
    /// Hanging under a menu bar item: its top centre at this point, kept
    /// on screen.
    Below(POINT),
    /// Horizontally centred, its top at this fraction of the display height
    /// (Spotlight).
    Centered { anchor: POINT, top: f32 },
    /// The whole display (Launchpad).
    FullScreen(POINT),
}

impl Placement {
    fn anchor(self) -> POINT {
        match self {
            Self::Below(point) | Self::Centered { anchor: point, .. } | Self::FullScreen(point) => {
                point
            }
        }
    }
}

/// What the host does after an event reached the sheet.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reply {
    Nothing,
    /// The sheet's look changed: build its visuals again.
    Redraw,
    Close,
}

/// What a sheet is built with.
pub struct Context {
    pub gfx: Gfx,
    pub look: Look,
    /// Physical pixels per logical pixel.
    pub scale: f32,
    /// The display's rectangle, physical pixels.
    pub screen: RECT,
}

impl Context {
    #[must_use]
    pub fn px(&self, logical: f32) -> f32 {
        (logical * self.scale).round()
    }

    #[must_use]
    pub fn ink(&self) -> Ink {
        if self.look.light {
            Ink::Dark
        } else {
            Ink::Light
        }
    }

    pub fn text(&self, text: &str, size: f32, bold: bool) -> Result<LabelBrush> {
        self.gfx
            .text_brush_sized(text, self.scale, size, bold, self.ink())
    }

    pub fn text_ink(&self, text: &str, size: f32, bold: bool, ink: Ink) -> Result<LabelBrush> {
        self.gfx.text_brush_sized(text, self.scale, size, bold, ink)
    }
}

/// One of Muelle's surfaces. Coordinates are physical pixels from the
/// sheet's top-left corner.
pub trait Sheet {
    /// Width and height for this display, physical pixels. Ignored for
    /// `Placement::FullScreen`.
    fn size(&mut self, cx: &Context) -> (f32, f32);
    /// The glass behind the content, with this corner radius in logical
    /// pixels; `None` draws none (the sheet draws its own backdrop).
    fn glass_radius(&self) -> Option<f32> {
        Some(tokens::size::PANEL_RADIUS)
    }
    fn build(&mut self, cx: &Context, layers: &VisualCollection) -> Result<()>;
    fn pointer_down(&mut self, _cx: &Context, _x: f32, _y: f32) -> Reply {
        Reply::Nothing
    }
    /// `pressed`: the left button is held (a drag).
    fn pointer_move(&mut self, _cx: &Context, _x: f32, _y: f32, _pressed: bool) -> Reply {
        Reply::Nothing
    }
    fn pointer_up(&mut self, _cx: &Context, _x: f32, _y: f32) -> Reply {
        Reply::Nothing
    }
    /// A right-click at `x`, `y`.
    fn secondary(&mut self, _cx: &Context, _x: f32, _y: f32) -> Reply {
        Reply::Nothing
    }
    fn wheel(&mut self, _cx: &Context, _delta: i16) -> Reply {
        Reply::Nothing
    }
    /// The horizontal wheel: a touchpad's sideways swipe. Positive is right.
    fn hwheel(&mut self, _cx: &Context, _delta: i16) -> Reply {
        Reply::Nothing
    }
    /// Asked after every event: wake the sheet once after this many
    /// milliseconds (a later answer moves the wake). For work that waits
    /// for quiet, such as the end of a touchpad gesture.
    fn wake_after(&mut self) -> Option<u32> {
        None
    }
    fn wake(&mut self, _cx: &Context) -> Reply {
        Reply::Nothing
    }
    fn key(&mut self, _cx: &Context, key: u16) -> Reply {
        if key == VK_ESCAPE.0 {
            Reply::Close
        } else {
            Reply::Nothing
        }
    }
    fn text(&mut self, _cx: &Context, _typed: char) -> Reply {
        Reply::Nothing
    }
    /// Opening grows it from a little under its size; false only fades it
    /// in, for a popover that must feel instant.
    fn grows(&self) -> bool {
        true
    }
    /// A click outside the sheet closes it (as macOS does) unless this is
    /// false.
    fn closes_outside(&self) -> bool {
        true
    }
    /// How often `tick` runs while the sheet shows, for live content; none
    /// by default, so a sheet costs nothing while it waits.
    /// The sheet's window exists, at `hwnd`: for a sheet that other threads
    /// post messages to.
    fn opened(&mut self, _hwnd: HWND) {}

    /// A message of `WM_APP` or above posted to the sheet's window.
    fn message(&mut self, _cx: &Context, _message: u32, _w: usize) -> Reply {
        Reply::Nothing
    }

    /// Whether closing gives the focus back to the window that had it. A
    /// sheet that activated another window says no.
    fn restores_focus(&self) -> bool {
        true
    }

    /// The text typed into the sheet's search field, if it has one.
    fn query(&self) -> Option<&str> {
        None
    }

    fn tick_ms(&self) -> Option<u32> {
        None
    }
    fn tick(&mut self, _cx: &Context) -> Reply {
        Reply::Nothing
    }
}

/// Set by the window procedure when the sheet loses the focus.
static DISMISSED: AtomicBool = AtomicBool::new(false);
/// A sheet is showing: another request toggles it closed instead.
static OPEN: AtomicBool = AtomicBool::new(false);
/// Asks the open sheet to close (a second click on what opened it).
static CLOSE_REQUESTED: AtomicBool = AtomicBool::new(false);
/// A menu the sheet opened is showing: it takes the focus and the mouse,
/// which must not count as the user leaving the sheet.
static MENU_OPEN: AtomicBool = AtomicBool::new(false);

/// Shows a menu over the sheet in `sheet` (its window): `show` runs the
/// menu's own loop. The sheet stays while it shows and gets the focus back
/// afterwards, so Esc closes the menu first and then the sheet.
pub fn with_menu<R>(sheet: HWND, show: impl FnOnce() -> R) -> R {
    MENU_OPEN.store(true, Ordering::Relaxed);
    let chosen = show();
    MENU_OPEN.store(false, Ordering::Relaxed);
    DISMISSED.store(false, Ordering::Relaxed);
    // SAFETY: `sheet` is the live window of the sheet that opened the menu.
    if !unsafe { activate(sheet) } {
        muelle_shell::log::line("hoja: no recuperó el foco tras el menú");
    }
    chosen
}
const FOCUS_TIMER: usize = 1;
const TICK_TIMER: usize = 2;
const WAKE_TIMER: usize = 3;
/// The release of the click that opened the sheet must not act in it.
const ARM_DELAY: Duration = Duration::from_millis(250);

/// Whether a sheet shows now.
#[must_use]
pub fn is_open() -> bool {
    OPEN.load(Ordering::Relaxed)
}

/// Closes the open sheet, if any, at its next message.
pub fn request_close() {
    if is_open() {
        CLOSE_REQUESTED.store(true, Ordering::Relaxed);
    }
}

/// Shows `sheet` until it closes. Runs a modal loop; the caller must not
/// hold the app state while it runs.
pub fn run(
    gfx: &Gfx,
    owner: HWND,
    sheet: &mut dyn Sheet,
    placement: Placement,
    look: Look,
) -> Result<()> {
    if OPEN.swap(true, Ordering::Relaxed) {
        return Ok(());
    }
    let result = Host::open(gfx, owner, sheet, placement, look).map(Host::run);
    OPEN.store(false, Ordering::Relaxed);
    CLOSE_REQUESTED.store(false, Ordering::Relaxed);
    // Give back what the surface used: Direct2D's caches and the memory the
    // software renderer kept for its textures, then the working set.
    if let Err(error) = gfx.release_caches() {
        muelle_shell::log::line(&format!("hoja: liberar memoria gráfica: {error:#}"));
    }
    muelle_shell::power::trim_memory();
    result
}

struct Host<'a> {
    hwnd: HWND,
    owner: HWND,
    target: windows::UI::Composition::Desktop::DesktopWindowTarget,
    root: ContainerVisual,
    content: ContainerVisual,
    sheet: &'a mut dyn Sheet,
    cx: Context,
    width: f32,
    height: f32,
    opened: Instant,
    pressed: bool,
    previous: HWND,
    full_screen: bool,
}

impl<'a> Host<'a> {
    fn open(
        gfx: &Gfx,
        owner: HWND,
        sheet: &'a mut dyn Sheet,
        placement: Placement,
        look: Look,
    ) -> Result<Self> {
        let monitor = muelle_shell::system::monitor_at(placement.anchor())
            .or_else(muelle_shell::system::primary_monitor)
            .ok_or_else(|| anyhow::anyhow!("sin pantalla"))?;
        let cx = Context {
            gfx: gfx.clone(),
            look,
            scale: monitor.scale,
            screen: monitor.screen,
        };
        let screen = monitor.screen;
        let full_screen = matches!(placement, Placement::FullScreen(_));
        let (width, height) = if full_screen {
            (
                (screen.right - screen.left) as f32,
                (screen.bottom - screen.top) as f32,
            )
        } else {
            sheet.size(&cx)
        };
        let margin = cx.px(6.0) as i32;
        let (w, h) = (width.ceil() as i32, height.ceil() as i32);
        let (left, top) = match placement {
            Placement::Below(anchor) => (
                (anchor.x - w / 2).clamp(
                    screen.left + margin,
                    (screen.right - margin - w).max(screen.left + margin),
                ),
                anchor.y + cx.px(4.0) as i32,
            ),
            Placement::Centered { top, .. } => (
                screen.left + (screen.right - screen.left - w) / 2,
                screen.top + ((screen.bottom - screen.top) as f32 * top) as i32,
            ),
            Placement::FullScreen(_) => (screen.left, screen.top),
        };

        let c = &gfx.compositor;
        let root = c.CreateContainerVisual()?;
        root.SetSize(Vector2::new(width, height))?;
        let content = c.CreateContainerVisual()?;
        content.SetSize(Vector2::new(width, height))?;
        root.Children()?.InsertAtTop(&content)?;

        let hwnd = create_window()?;
        // SAFETY: `hwnd` is the live window created above.
        let target = unsafe {
            c.cast::<ICompositorDesktopInterop>()?
                .CreateDesktopWindowTarget(hwnd, true)?
        };
        target.SetRoot(&root)?;
        let mut host = Self {
            hwnd,
            owner,
            target,
            root,
            content,
            sheet,
            cx,
            width,
            height,
            opened: Instant::now(),
            pressed: false,
            previous: HWND::default(),
            full_screen,
        };
        host.sheet.opened(hwnd);
        host.build()?;
        host.appear(match placement {
            Placement::Below(_) => Vector2::new(width / 2.0, 0.0),
            _ => Vector2::new(width / 2.0, height / 2.0),
        })?;

        DISMISSED.store(false, Ordering::Relaxed);
        CLOSE_REQUESTED.store(false, Ordering::Relaxed);
        // SAFETY: Our own window; the previous foreground is restored on close.
        unsafe {
            host.previous = GetForegroundWindow();
            SetWindowPos(hwnd, None, left, top, w, h, SWP_NOACTIVATE)?;
            let _ = ShowWindow(hwnd, SW_SHOW);
            if !activate(hwnd) {
                muelle_shell::log::line("hoja: Windows no le dio el foco");
            }
            if !full_screen && host.sheet.closes_outside() {
                SetCapture(hwnd);
            }
            SetTimer(Some(hwnd), FOCUS_TIMER, 250, None);
            if let Some(every) = host.sheet.tick_ms() {
                SetTimer(Some(hwnd), TICK_TIMER, every.max(250), None);
            }
        }
        Ok(host)
    }

    fn build(&mut self) -> Result<()> {
        let layers = self.content.Children()?;
        layers.RemoveAll()?;
        if let Some(radius) = self.sheet.glass_radius() {
            let panel = Theme::for_popup_look(self.cx.look).panel(
                &self.cx.gfx,
                Vector2::new(self.width, self.height),
                radius * self.cx.scale,
                (tokens::size::HAIRLINE * self.cx.scale).max(1.0),
            )?;
            layers.InsertAtTop(&panel)?;
        }
        self.sheet.build(&self.cx, &layers)
    }

    /// Follows a sheet whose size changed with its content (Spotlight's
    /// results, the Wi-Fi list turned on): the window keeps its top left.
    fn refit(&mut self) -> Result<()> {
        if self.full_screen {
            return Ok(());
        }
        let (width, height) = self.sheet.size(&self.cx);
        if (width - self.width).abs() < 0.5 && (height - self.height).abs() < 0.5 {
            return Ok(());
        }
        self.width = width;
        self.height = height;
        let size = Vector2::new(width, height);
        self.root.SetSize(size)?;
        self.content.SetSize(size)?;
        // SAFETY: Our own live window.
        unsafe {
            SetWindowPos(
                self.hwnd,
                None,
                0,
                0,
                width.ceil() as i32,
                height.ceil() as i32,
                SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE,
            )?;
        }
        Ok(())
    }

    /// Fades in and grows from a little under its size around `center`,
    /// eased out; the growth ends early and holds at exactly 1, so the
    /// opening ends at rest on whole pixels (see `muelle_core::motion`).
    fn appear(&self, center: Vector2) -> Result<()> {
        if !muelle_shell::system::animations_enabled() {
            return Ok(());
        }
        let c = &self.cx.gfx.compositor;
        let ease: CompositionEasingFunction = ease(c)?.cast()?;
        let duration = TimeSpan {
            Duration: tokens::motion::PANEL_IN_MS * 10_000,
        };
        let fade = c.CreateScalarKeyFrameAnimation()?;
        fade.SetDuration(duration)?;
        fade.InsertKeyFrame(0.0, 0.0)?;
        fade.InsertKeyFrameWithEasingFunction(1.0, 1.0, &ease)?;
        let start = tokens::motion::PANEL_START_SCALE;
        let grow = c.CreateVector3KeyFrameAnimation()?;
        grow.SetDuration(duration)?;
        grow.InsertKeyFrame(0.0, Vector3::new(start, start, 1.0))?;
        grow.InsertKeyFrameWithEasingFunction(
            tokens::motion::SCALE_DONE,
            Vector3::new(1.0, 1.0, 1.0),
            &ease,
        )?;
        grow.InsertKeyFrame(1.0, Vector3::new(1.0, 1.0, 1.0))?;
        self.root
            .SetCenterPoint(Vector3::new(center.X.round(), center.Y.round(), 0.0))?;
        self.root.StartAnimation(h!("Opacity"), &fade)?;
        if self.sheet.grows() {
            self.root.StartAnimation(h!("Scale"), &grow)?;
        }
        Ok(())
    }

    fn run(mut self) {
        let mut msg = MSG::default();
        loop {
            if DISMISSED.load(Ordering::Relaxed) || CLOSE_REQUESTED.load(Ordering::Relaxed) {
                break;
            }
            // SAFETY: Standard message retrieval into a valid MSG.
            let got = unsafe { GetMessageW(&mut msg, None, 0, 0) };
            if got.0 > 0 {
                // Every key press is translated, the sheet's own included:
                // the characters typed come from this, as WM_CHAR.
                // SAFETY: A message retrieved above.
                unsafe {
                    let _ = TranslateMessage(&msg);
                }
            }
            if got.0 <= 0 {
                if got.0 == 0 {
                    // Leave WM_QUIT for the dock's own loop.
                    // SAFETY: Re-posts the quit request on this thread.
                    unsafe { PostQuitMessage(msg.wParam.0 as i32) };
                }
                break;
            }
            let reply = self.handle(&msg);
            if reply.is_some()
                && let Some(after) = self.sheet.wake_after()
            {
                // SAFETY: A one-shot timer of our own window, killed when it
                // fires or the window closes.
                unsafe {
                    SetTimer(Some(self.hwnd), WAKE_TIMER, after.max(10), None);
                }
            }
            match reply {
                None => {
                    // SAFETY: Dispatching a message retrieved above.
                    unsafe {
                        DispatchMessageW(&msg);
                    }
                }
                Some(Reply::Close) => break,
                Some(Reply::Redraw) => {
                    if let Err(error) = self.refit().and_then(|()| self.build()) {
                        eprintln!("muelle: panel: {error:#}");
                        break;
                    }
                }
                Some(Reply::Nothing) => {}
            }
        }
        self.close();
    }

    /// `None`: not the sheet's; dispatch it.
    fn handle(&mut self, msg: &MSG) -> Option<Reply> {
        if msg.hwnd != self.hwnd {
            return None;
        }
        let x = (msg.lParam.0 & 0xFFFF) as i16 as f32;
        let y = ((msg.lParam.0 >> 16) & 0xFFFF) as i16 as f32;
        let inside = x >= 0.0 && y >= 0.0 && x < self.width && y < self.height;
        let armed = self.opened.elapsed() > ARM_DELAY;
        Some(match msg.message {
            WM_TIMER if msg.wParam.0 == TICK_TIMER => self.sheet.tick(&self.cx),
            WM_TIMER if msg.wParam.0 == WAKE_TIMER => {
                // SAFETY: Our own timer.
                unsafe {
                    let _ = KillTimer(Some(self.hwnd), WAKE_TIMER);
                }
                self.sheet.wake(&self.cx)
            }
            message if message >= WM_APP => self.sheet.message(&self.cx, message, msg.wParam.0),
            WM_TIMER if msg.wParam.0 == FOCUS_TIMER => {
                // SAFETY: Read-only query.
                let front = unsafe { GetForegroundWindow() };
                if front != self.hwnd && armed && !MENU_OPEN.load(Ordering::Relaxed) {
                    Reply::Close
                } else {
                    Reply::Nothing
                }
            }
            WM_MOUSEMOVE => self.sheet.pointer_move(&self.cx, x, y, self.pressed),
            WM_LBUTTONDOWN | WM_RBUTTONDOWN => {
                if !inside && !self.full_screen {
                    Reply::Close
                } else if msg.message == WM_LBUTTONDOWN {
                    self.pressed = true;
                    self.sheet.pointer_down(&self.cx, x, y)
                } else {
                    Reply::Nothing
                }
            }
            WM_RBUTTONUP if inside => self.sheet.secondary(&self.cx, x, y),
            WM_LBUTTONUP => {
                let was_pressed = std::mem::take(&mut self.pressed);
                if !was_pressed && !armed {
                    Reply::Nothing
                } else {
                    self.sheet.pointer_up(&self.cx, x, y)
                }
            }
            WM_MOUSEWHEEL => self
                .sheet
                .wheel(&self.cx, ((msg.wParam.0 >> 16) & 0xFFFF) as i16),
            WM_MOUSEHWHEEL => self
                .sheet
                .hwheel(&self.cx, ((msg.wParam.0 >> 16) & 0xFFFF) as i16),
            WM_KEYDOWN | WM_SYSKEYDOWN => self.sheet.key(&self.cx, msg.wParam.0 as u16),
            WM_CHAR => match char::from_u32(msg.wParam.0 as u32) {
                Some(typed) if !typed.is_control() => {
                    let reply = self.sheet.text(&self.cx, typed);
                    trace_query(self.sheet.query());
                    reply
                }
                // Backspace, Enter and Escape arrive as keys.
                _ => Reply::Nothing,
            },
            _ => return None,
        })
    }

    fn close(self) {
        trace(|| "hoja: cerrada".to_owned());
        let _ = self.target.SetRoot(None);
        // SAFETY: Our own window, destroyed once; the owner gets a message so
        // its loop notices, and the previous foreground comes back unless the
        // user activated something else meanwhile.
        unsafe {
            let foreground = GetForegroundWindow();
            let restore = self.sheet.restores_focus()
                && (foreground == self.hwnd || foreground == self.owner);
            let _ = KillTimer(Some(self.hwnd), FOCUS_TIMER);
            let _ = KillTimer(Some(self.hwnd), TICK_TIMER);
            let _ = KillTimer(Some(self.hwnd), WAKE_TIMER);
            let _ = ReleaseCapture();
            let _ = DestroyWindow(self.hwnd);
            let _ = PostMessageW(Some(self.owner), WM_NULL, WPARAM(0), LPARAM(0));
            if restore && !self.previous.is_invalid() {
                let _ = SetForegroundWindow(self.previous);
            }
        }
    }
}

/// The opening's ease-out curve, shared by every surface.
pub fn ease(
    c: &windows::UI::Composition::Compositor,
) -> Result<windows::UI::Composition::CubicBezierEasingFunction> {
    let [x1, y1, x2, y2] = tokens::motion::EASE;
    Ok(c.CreateCubicBezierEasingFunction(Vector2::new(x1, y1), Vector2::new(x2, y2))?)
}

/// For the typing test on the Windows runner only: what is typed is the
/// user's, so it is written down only when that test asks for it.
fn trace_query(query: Option<&str>) {
    if let Some(query) = query {
        trace(|| format!("hoja, consulta: {query:?}"));
    }
}

/// Writes `line` to the log when the Windows runner's tests ask for it
/// (`MUELLE_TRACE_SHEETS`); costs one check otherwise.
pub fn trace(line: impl FnOnce() -> String) {
    static TRACE: OnceLock<bool> = OnceLock::new();
    if *TRACE.get_or_init(|| std::env::var_os("MUELLE_TRACE_SHEETS").is_some()) {
        muelle_shell::log::line(&line());
    }
}

/// Makes `hwnd` the foreground window with the keyboard focus, and says
/// whether it is. Windows refuses a plain request from a process that did
/// not get the last input (a surface opened from a hook's message, or
/// after another app took the foreground); joining the input of the window
/// in front for the call is accepted.
///
/// # Safety
/// `hwnd` must be a live window of this thread.
unsafe fn activate(hwnd: HWND) -> bool {
    // SAFETY: See above; the input queues are joined only for the call.
    unsafe {
        let focused = || GetForegroundWindow() == hwnd && GetFocus() == hwnd;
        if SetForegroundWindow(hwnd).as_bool() {
            let _ = SetFocus(Some(hwnd));
            if focused() {
                return true;
            }
        }
        let front = GetForegroundWindow();
        let theirs = GetWindowThreadProcessId(front, None);
        let ours = GetCurrentThreadId();
        let joined =
            theirs != 0 && theirs != ours && AttachThreadInput(ours, theirs, true).as_bool();
        let _ = BringWindowToTop(hwnd);
        let _ = SetForegroundWindow(hwnd);
        let _ = SetActiveWindow(hwnd);
        let _ = SetFocus(Some(hwnd));
        if joined {
            let _ = AttachThreadInput(ours, theirs, false);
        }
        focused()
    }
}

fn create_window() -> Result<HWND> {
    static CLASS: OnceLock<()> = OnceLock::new();
    // SAFETY: The class is registered once with a procedure that lives for
    // the whole process; the window is configured before it is shown.
    unsafe {
        let instance = GetModuleHandleW(None)?;
        let class = w!("MuelleSheet");
        CLASS.get_or_init(|| {
            RegisterClassW(&WNDCLASSW {
                lpfnWndProc: Some(sheet_proc),
                hInstance: instance.into(),
                lpszClassName: class,
                hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
                ..Default::default()
            });
        });
        let hwnd = CreateWindowExW(
            WS_EX_NOREDIRECTIONBITMAP | WS_EX_TOPMOST | WS_EX_TOOLWINDOW,
            class,
            w!("Muelle"),
            WS_POPUP,
            0,
            0,
            0,
            0,
            None,
            None,
            Some(instance.into()),
            None,
        )?;
        crate::menu::apply_popup_frame(hwnd);
        Ok(hwnd)
    }
}

unsafe extern "system" fn sheet_proc(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    let menu = MENU_OPEN.load(Ordering::Relaxed);
    match msg {
        WM_ACTIVATE if (w.0 & 0xFFFF) as u32 == WA_INACTIVE && !menu => {
            DISMISSED.store(true, Ordering::Relaxed);
        }
        WM_CAPTURECHANGED if l.0 != 0 && l.0 != hwnd.0 as isize && !menu => {
            DISMISSED.store(true, Ordering::Relaxed);
        }
        WM_CANCELMODE if !menu => DISMISSED.store(true, Ordering::Relaxed),
        // Releasing the Alt of Alt+Space over the sheet would start the
        // keyboard menu mode, which swallows what is typed next.
        WM_SYSCOMMAND if (w.0 & 0xFFF0) as u32 == SC_KEYMENU => return LRESULT(0),
        WM_SETCURSOR => {
            // SAFETY: The stock arrow cursor is owned by Windows.
            if let Ok(arrow) = unsafe { LoadCursorW(None, IDC_ARROW) } {
                unsafe { SetCursor(Some(arrow)) };
            }
            return LRESULT(1);
        }
        _ => {}
    }
    // SAFETY: Default handling for our own window.
    unsafe { DefWindowProcW(hwnd, msg, w, l) }
}

/* ------------------------------------------------- Drawing helpers */

/// A filled rounded rectangle.
pub fn rounded(
    cx: &Context,
    layers: &VisualCollection,
    rect: (f32, f32, f32, f32),
    radius: f32,
    color: Color,
) -> Result<()> {
    let c = &cx.gfx.compositor;
    let (x, y, width, height) = rect;
    let geometry = c.CreateRoundedRectangleGeometry()?;
    geometry.SetSize(Vector2::new(width, height))?;
    geometry.SetCornerRadius(Vector2::new(radius, radius))?;
    let shape = c.CreateSpriteShapeWithGeometry(&geometry)?;
    shape.SetFillBrush(&c.CreateColorBrushWithColor(color)?)?;
    let visual = c.CreateShapeVisual()?;
    visual.SetSize(Vector2::new(width, height))?;
    visual.SetOffset(Vector3::new(x.round(), y.round(), 0.0))?;
    visual.Shapes()?.Append(&shape)?;
    layers.InsertAtTop(&visual)?;
    Ok(())
}

/// A brush at a position, its own size.
pub fn place(
    cx: &Context,
    layers: &VisualCollection,
    brush: &CompositionBrush,
    rect: (f32, f32, f32, f32),
) -> Result<SpriteVisual> {
    let (x, y, width, height) = rect;
    let sprite = cx.gfx.compositor.CreateSpriteVisual()?;
    sprite.SetBrush(brush)?;
    sprite.SetSize(Vector2::new(width, height))?;
    sprite.SetOffset(Vector3::new(x.round(), y.round(), 0.0))?;
    layers.InsertAtTop(&sprite)?;
    Ok(sprite)
}

/// Text with its top-left at `(x, y)`; returns its width.
pub fn label(
    cx: &Context,
    layers: &VisualCollection,
    brush: &LabelBrush,
    x: f32,
    y: f32,
) -> Result<f32> {
    place(
        cx,
        layers,
        &brush.brush.cast()?,
        (x, y, brush.width, brush.height),
    )?;
    Ok(brush.width)
}

/// A rectangle that receives clicks, physical pixels.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Hit {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

impl Hit {
    #[must_use]
    pub const fn new(x: f32, y: f32, width: f32, height: f32) -> Self {
        Self {
            x,
            y,
            width,
            height,
        }
    }

    #[must_use]
    pub fn contains(&self, x: f32, y: f32) -> bool {
        x >= self.x && y >= self.y && x < self.x + self.width && y < self.y + self.height
    }

    /// Where `x` falls across it, from 0 to 1.
    #[must_use]
    pub fn fraction(&self, x: f32) -> f32 {
        if self.width <= 0.0 {
            0.0
        } else {
            ((x - self.x) / self.width).clamp(0.0, 1.0)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::Hit;

    #[test]
    fn hits_include_their_top_left_and_exclude_their_far_edges() {
        let hit = Hit::new(10.0, 20.0, 30.0, 40.0);
        assert!(hit.contains(10.0, 20.0));
        assert!(!hit.contains(40.0, 30.0));
        assert!(!hit.contains(20.0, 60.0));
    }

    #[test]
    fn slider_fraction_is_clamped() {
        let hit = Hit::new(0.0, 0.0, 100.0, 10.0);
        assert_eq!(hit.fraction(-5.0), 0.0);
        assert_eq!(hit.fraction(50.0), 0.5);
        assert_eq!(hit.fraction(500.0), 1.0);
    }
}
