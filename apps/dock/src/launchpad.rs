//! Launchpad: every installed app in a full-screen grid over the blurred
//! desktop, with a search field that filters as you type and pages that turn
//! with the wheel, the arrow keys or a swipe.
//!
//! It exists only while it shows. The list of apps is kept for a few
//! minutes so that opening it again is quick. Icons come from Muelle's icon
//! cache on disk; those not there yet are drawn as tiles while a helper
//! process reads them (see `helper`), so the shell never loads into the
//! dock. Each page is drawn once and kept while Launchpad shows: turning a
//! page only moves a strip of drawn pages, as a compositor animation, and
//! a touchpad drags the strip with the fingers.

use std::{
    collections::{HashMap, HashSet},
    sync::Mutex,
    time::{Duration, Instant},
};

use anyhow::Result;
use muelle_core::{
    paging::{self, Step, Swipe},
    search,
};
use muelle_shell::{apps::App, icon_cache::IconCache};
use windows::{
    Foundation::TimeSpan,
    UI::Composition::{CompositionBrush, ContainerVisual, VisualCollection},
    Win32::{
        Foundation::HWND,
        UI::{
            Input::KeyboardAndMouse::{
                VK_BACK, VK_DOWN, VK_END, VK_ESCAPE, VK_HOME, VK_LEFT, VK_NEXT, VK_PRIOR,
                VK_RETURN, VK_RIGHT, VK_UP,
            },
            WindowsAndMessaging::WM_APP,
        },
    },
    core::{Interface, h},
};
use windows_numerics::{Vector2, Vector3};

use crate::{
    gfx::Ink,
    sheet::{self, Context, Hit, Reply, Sheet},
    tokens::{self, rgba},
};

/// The grid, as macOS lays it out on a laptop display.
const COLUMNS: usize = 7;
const ROWS: usize = 5;
/// The "Other" folder's place among the shown entries.
const FOLDER: usize = usize::MAX;
/// Posted to Launchpad's window when the helper has cached icons.
const ICONS_READY: u32 = WM_APP + 70;
/// Quiet time after a page shows before the next one is drawn ahead.
const AHEAD_MS: u32 = 120;
/// How long Launchpad takes to fade away once an app is dragged out of it.
const LEAVE_MS: u32 = 200;
/// The list of apps is read again after this long.
const INDEX_AGE: Duration = Duration::from_secs(300);

static INDEX: Mutex<Option<(Instant, Vec<App>)>> = Mutex::new(None);

/// The installed apps, from the last few minutes' reading when there is one.
pub fn apps() -> Vec<App> {
    let mut index = INDEX
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    if let Some((read, apps)) = index.as_ref()
        && read.elapsed() < INDEX_AGE
    {
        return apps.clone();
    }
    let apps = crate::helper::installed_apps();
    *index = Some((Instant::now(), apps.clone()));
    apps
}

pub struct Launchpad {
    apps: Vec<App>,
    query: String,
    /// Indexes into `apps` that match the query, in the order shown.
    shown: Vec<usize>,
    page: usize,
    cache: IconCache,
    window: isize,
    /// The backdrop, drawn once.
    backdrop: Option<ContainerVisual>,
    /// The drawn pages side by side, one screen apart; moved to turn.
    strip: Option<ContainerVisual>,
    /// Each drawn page and where its apps are.
    pages: HashMap<usize, (ContainerVisual, Vec<(Hit, usize)>)>,
    /// Apps whose icon is not on disk yet, drawn as tiles.
    waiting: HashSet<usize>,
    /// Asked of the helper already, so asked once.
    asked: HashSet<usize>,
    dots: Vec<(Hit, usize)>,
    /// Windows' administrative tools, shown in the "Other" folder.
    other: HashSet<usize>,
    /// The "Other" folder is open.
    in_folder: bool,
    /// Apps hidden with a right-click, by id, as saved in the settings.
    hidden: Vec<String>,
    /// Saved, and the dock told, once Launchpad has closed: a settings
    /// write or a dock refresh while it shows can take its focus.
    hidden_changed: bool,
    /// Dock ids to keep in the dock, or take out, once Launchpad closes.
    pin_toggles: Vec<String>,
    press: Option<(f32, f32)>,
    /// The app under the press: pulled away, it is dragged to the dock.
    pressed_app: Option<usize>,
    dragging: bool,
    /// An app was dragged out: the dock has the drag, Launchpad fades away.
    leaving: bool,
    swipe: Swipe,
    wake: Option<u32>,
    width: f32,
}

impl Launchpad {
    #[must_use]
    pub fn new() -> Self {
        let hidden = muelle_config::load(&muelle_config::default_path())
            .ok()
            .flatten()
            .map(|config| config.launchpad_hidden)
            .unwrap_or_default();
        let apps: Vec<App> = apps()
            .into_iter()
            .filter(|app| !hidden.contains(&app.id))
            .collect();
        let other = apps
            .iter()
            .enumerate()
            .filter(|(_, app)| muelle_core::catalog::is_other(&app.name, &app.id))
            .map(|(index, _)| index)
            .collect();
        let mut launchpad = Self {
            apps,
            query: String::new(),
            shown: Vec::new(),
            page: 0,
            cache: IconCache::default(),
            window: 0,
            backdrop: None,
            strip: None,
            pages: HashMap::new(),
            waiting: HashSet::new(),
            asked: HashSet::new(),
            dots: Vec::new(),
            other,
            in_folder: false,
            hidden,
            hidden_changed: false,
            pin_toggles: Vec::new(),
            press: None,
            pressed_app: None,
            dragging: false,
            leaving: false,
            swipe: Swipe::new(),
            wake: None,
            width: 0.0,
        };
        launchpad.shown = launchpad.entries();
        launchpad
    }

    /// What shows for the query: every match when searching; otherwise the
    /// apps with the "Other" folder last, or the folder's tools.
    fn entries(&self) -> Vec<usize> {
        if !self.query.is_empty() {
            return search::rank(
                self.apps.iter().map(|app| app.name.as_str()),
                &self.query,
                usize::MAX,
            );
        }
        let mut entries: Vec<usize> = (0..self.apps.len())
            .filter(|index| self.other.contains(index) == self.in_folder)
            .collect();
        if !self.in_folder && !self.other.is_empty() {
            entries.push(FOLDER);
        }
        entries
    }

    /// The folder's first tools, for its tile.
    fn folder_preview(&self) -> Vec<usize> {
        let mut tools: Vec<usize> = self.other.iter().copied().collect();
        tools.sort_unstable();
        tools.truncate(4);
        tools
    }

    /// Hides `index` from Launchpad and saves it, so Settings can show it
    /// again.
    fn hide(&mut self, index: usize) -> Reply {
        let Some(app) = self.apps.get(index) else {
            return Reply::Nothing;
        };
        self.hidden.push(app.id.clone());
        self.hidden_changed = true;
        self.shown.retain(|&shown| shown != index);
        self.other.remove(&index);
        let page = self.page.min(self.pages() - 1);
        self.forget_pages();
        self.page = page;
        self.place_strip(0.0, false);
        Reply::Redraw
    }

    /// What waited for Launchpad to close: the hidden apps saved, Keep in
    /// Dock applied.
    pub fn finish(self) {
        if self.hidden_changed {
            let patch = serde_json::Map::from_iter([(
                "launchpadHidden".to_owned(),
                serde_json::json!(self.hidden),
            )]);
            if let Err(error) =
                muelle_config::update_preferences(&muelle_config::default_path(), patch)
            {
                muelle_shell::log::line(&format!("launchpad: ocultar: {error}"));
            }
        }
        for id in self.pin_toggles {
            crate::app::toggle_pin(id);
        }
    }

    /// An app's menu, as the dock's: Open, Run as administrator, Open file
    /// location, Keep in Dock, Hide from Launchpad, Uninstall….
    fn app_menu(&mut self, cx: &Context, index: usize, x: f32, y: f32) -> Reply {
        use crate::menu::{self, MenuItem};
        const OPEN: u32 = 1;
        const ADMIN: u32 = 2;
        const LOCATION: u32 = 3;
        const PIN: u32 = 4;
        const HIDE: u32 = 5;
        const UNINSTALL: u32 = 6;
        let Some(app) = self.apps.get(index).cloned() else {
            return Reply::Nothing;
        };
        let t = crate::strings::text();
        let program = muelle_shell::apps::program_of(&app.id);
        let dock_id = dock_id(&app.id, program.as_deref());
        // A toggle waiting for Launchpad to close counts already.
        let pinned = crate::app::is_pinned(&dock_id)
            != (self.pin_toggles.iter().filter(|id| **id == dock_id).count() % 2 == 1);
        let action = |command, label: &str, enabled: bool| MenuItem::Action {
            command,
            label: label.to_owned(),
            checked: false,
            enabled,
            icon: None,
        };
        let items = [
            action(OPEN, t.open, true),
            action(ADMIN, t.run_as_admin, program.is_some()),
            action(LOCATION, t.open_file_location, program.is_some()),
            MenuItem::Separator,
            action(
                PIN,
                if pinned {
                    t.remove_from_dock
                } else {
                    t.keep_in_dock
                },
                true,
            ),
            action(HIDE, t.hide_from_launchpad, true),
            MenuItem::Separator,
            action(UNINSTALL, t.uninstall, true),
        ];
        let anchor = windows::Win32::Foundation::POINT {
            x: cx.screen.left + x as i32,
            y: cx.screen.top + y as i32,
        };
        let owner = HWND(self.window as *mut _);
        sheet::trace(|| format!("launchpad: menú de {}", app.name));
        let chosen = sheet::with_menu(owner, || {
            menu::show(
                &cx.gfx,
                owner,
                &items,
                anchor,
                cx.look,
                menu::Placement::Pointer,
            )
        });
        sheet::trace(|| "launchpad: menú cerrado".to_owned());
        let shell = |action| {
            if let Err(error) = crate::shell_work::dispatch(action) {
                muelle_shell::log::line(&format!("launchpad: {error:#}"));
                crate::shell_work::notify_not_started();
            }
        };
        match chosen {
            Some(OPEN) => self.launch(index),
            Some(ADMIN) => {
                shell(crate::shell_work::Action::OpenAsAdmin {
                    id: program.unwrap_or(app.id),
                });
                Reply::Close
            }
            Some(LOCATION) => {
                if let Some(path) = program {
                    shell(crate::shell_work::Action::Reveal { path });
                }
                Reply::Close
            }
            Some(PIN) => {
                self.pin_toggles.push(dock_id);
                Reply::Nothing
            }
            Some(HIDE) => self.hide(index),
            Some(UNINSTALL) => {
                shell(crate::shell_work::Action::Uninstall {
                    name: app.name,
                    program,
                });
                Reply::Close
            }
            _ => Reply::Nothing,
        }
    }

    fn per_page() -> usize {
        COLUMNS * ROWS
    }

    fn pages(&self) -> usize {
        self.shown.len().div_ceil(Self::per_page()).max(1)
    }

    fn has_previous(&self) -> bool {
        self.page > 0
    }

    fn has_next(&self) -> bool {
        self.page + 1 < self.pages()
    }

    /// Forgets the drawn pages: the apps shown changed.
    fn forget_pages(&mut self) {
        if let Some(strip) = &self.strip
            && let Ok(children) = strip.Children()
        {
            let _ = children.RemoveAll();
        }
        self.pages.clear();
    }

    fn filter(&mut self) {
        if !self.query.is_empty() {
            self.in_folder = false;
        }
        self.shown = self.entries();
        self.page = 0;
        self.swipe = Swipe::new();
        self.forget_pages();
        self.place_strip(0.0, false);
    }

    /// Moves the strip to show the current page pulled by `pull` (a part
    /// of a page), animated or at once.
    fn place_strip(&self, pull: f32, animated: bool) {
        let Some(strip) = &self.strip else {
            return;
        };
        let x = (-(self.page as f32) + pull) * self.width;
        let _ = strip.StopAnimation(h!("Offset"));
        if !animated || !muelle_shell::system::animations_enabled() {
            let _ = strip.SetOffset(Vector3::new(x.round(), 0.0, 0.0));
            return;
        }
        let slide = (|| -> windows::core::Result<()> {
            let c = strip.Compositor()?;
            let animation = c.CreateVector3KeyFrameAnimation()?;
            animation.SetDuration(TimeSpan {
                Duration: tokens::motion::PAGE_MS * 10_000,
            })?;
            let [x1, y1, x2, y2] = tokens::motion::EASE;
            let ease =
                c.CreateCubicBezierEasingFunction(Vector2::new(x1, y1), Vector2::new(x2, y2))?;
            animation.InsertExpressionKeyFrame(0.0, h!("this.StartingValue"))?;
            animation.InsertKeyFrameWithEasingFunction(
                1.0,
                Vector3::new(x.round(), 0.0, 0.0),
                &ease,
            )?;
            strip.StartAnimation(h!("Offset"), &animation)?;
            // The resting value, for what reads it after the animation.
            strip.SetOffset(Vector3::new(x.round(), 0.0, 0.0))
        })();
        if slide.is_err() {
            let _ = strip.SetOffset(Vector3::new(x.round(), 0.0, 0.0));
        }
    }

    fn turn(&mut self, cx: &Context, by: i32) -> Reply {
        let target = (self.page as i32 + by).clamp(0, self.pages() as i32 - 1) as usize;
        if target == self.page {
            self.place_strip(0.0, true);
            return Reply::Nothing;
        }
        self.page = target;
        let started = Instant::now();
        let drawn = self.pages.contains_key(&target);
        if let Err(error) = self.ensure_page(cx, target) {
            muelle_shell::log::line(&format!("launchpad: página: {error:#}"));
        }
        self.place_strip(0.0, true);
        sheet::trace(|| {
            format!(
                "launchpad: página {target} en {} ms ({})",
                started.elapsed().as_millis(),
                if drawn { "ya dibujada" } else { "nueva" }
            )
        });
        self.wake = Some(AHEAD_MS);
        // Only the page dots change; the pages are already drawn.
        Reply::Redraw
    }

    /// Follows a touchpad's or a drag's pull, drawing the page it reveals.
    fn follow(&mut self, cx: &Context, pull: f32) {
        let neighbour = if pull < 0.0 {
            self.has_next().then(|| self.page + 1)
        } else {
            self.has_previous().then(|| self.page.wrapping_sub(1))
        };
        if let Some(page) = neighbour {
            let _ = self.ensure_page(cx, page);
        }
        self.place_strip(pull, false);
    }

    /// An app pulled out of the grid: the dock takes the drag over, with
    /// the app's icon, and Launchpad fades away (macOS lets the desktop
    /// show, so the icon can be dropped in the dock).
    fn drag_out(&mut self, cx: &Context, index: usize) -> Reply {
        let Some(app) = self.apps.get(index) else {
            return Reply::Nothing;
        };
        let program = muelle_shell::apps::program_of(&app.id);
        let id = dock_id(&app.id, program.as_deref());
        let (_, _, _, side, _) = Self::grid(cx);
        let icon = self
            .cache
            .cached(&app.id, side as u32)
            .map(|visual| visual.icon.clone());
        sheet::trace(|| format!("launchpad: {} sale hacia el dock", app.name));
        self.press = None;
        self.pressed_app = None;
        self.leaving = true;
        self.wake = Some(LEAVE_MS + 20);
        crate::app::start_launchpad_drag(id, icon);
        Reply::Redraw
    }

    /// Fades everything shown out, from where it is.
    fn fade_out(cx: &Context, layers: &VisualCollection) -> Result<()> {
        let c = &cx.gfx.compositor;
        let fade = c.CreateScalarKeyFrameAnimation()?;
        fade.SetDuration(TimeSpan {
            Duration: i64::from(LEAVE_MS) * 10_000,
        })?;
        fade.InsertExpressionKeyFrame(0.0, h!("this.StartingValue"))?;
        fade.InsertKeyFrameWithEasingFunction(1.0, 0.0, &sheet::ease(c)?)?;
        let visuals = layers.First()?;
        while visuals.HasCurrent()? {
            visuals.Current()?.StartAnimation(h!("Opacity"), &fade)?;
            visuals.MoveNext()?;
        }
        Ok(())
    }

    fn launch(&mut self, index: usize) -> Reply {
        if index == FOLDER {
            self.in_folder = true;
            self.filter();
            return Reply::Redraw;
        }
        if let Some(app) = self.apps.get(index)
            && let Err(error) = muelle_shell::launcher::open(&app.id)
        {
            eprintln!("muelle: launchpad: {error}");
        }
        Reply::Close
    }

    /// The grid's measures on this display: top, cell width and height,
    /// icon side and side margin.
    fn grid(cx: &Context) -> (f32, f32, f32, f32, f32) {
        let width = (cx.screen.right - cx.screen.left) as f32;
        let height = (cx.screen.bottom - cx.screen.top) as f32;
        let top = cx.px(36.0) + cx.px(30.0) + cx.px(40.0);
        let bottom = height - cx.px(150.0);
        // Cells as wide as a macOS Launchpad's, narrower when the display
        // is; the grid is centred, so no column ever runs off the edge.
        let cell_w = ((width - 2.0 * cx.px(24.0)) / COLUMNS as f32)
            .min(cx.px(tokens::size::LAUNCHPAD_ICON) * 2.1)
            .max(1.0);
        let side_margin = ((width - cell_w * COLUMNS as f32) / 2.0).max(0.0);
        let cell_h = ((bottom - top) / ROWS as f32).max(cx.px(90.0));
        let icon_side = cx
            .px(tokens::size::LAUNCHPAD_ICON)
            .min(cell_h - cx.px(30.0))
            .min(cell_w - cx.px(16.0))
            .max(cx.px(32.0));
        (top, cell_w, cell_h, icon_side, side_margin)
    }

    /// Draws `page` into the strip unless it is there already.
    fn ensure_page(&mut self, cx: &Context, page: usize) -> Result<()> {
        if self.pages.contains_key(&page) {
            return Ok(());
        }
        let Some(strip) = self.strip.clone() else {
            return Ok(());
        };
        let c = &cx.gfx.compositor;
        let height = (cx.screen.bottom - cx.screen.top) as f32;
        let container = c.CreateContainerVisual()?;
        container.SetSize(Vector2::new(self.width, height))?;
        container.SetOffset(Vector3::new(page as f32 * self.width, 0.0, 0.0))?;
        let cells = container.Children()?;
        let (top, cell_w, cell_h, icon_side, side_margin) = Self::grid(cx);
        let mut hits = Vec::new();
        let mut missing = Vec::new();
        let on_page: Vec<usize> = self
            .shown
            .iter()
            .skip(page * Self::per_page())
            .take(Self::per_page())
            .copied()
            .collect();
        for (slot, index) in on_page.into_iter().enumerate() {
            let (row, column) = (slot / COLUMNS, slot % COLUMNS);
            let x = side_margin + column as f32 * cell_w;
            let y = top + row as f32 * cell_h;
            let icon_x = x + (cell_w - icon_side) / 2.0;
            if index == FOLDER {
                self.draw_folder(cx, &cells, (icon_x, y, icon_side), cell_w)?;
                hits.push((
                    Hit::new(x, y - cx.px(4.0), cell_w, icon_side + cx.px(28.0)),
                    index,
                ));
                continue;
            }
            let app = &self.apps[index];
            if page == 0 && slot == 0 {
                // For the surface test, which right-clicks it.
                sheet::trace(|| {
                    format!(
                        "launchpad: primer icono en {},{}",
                        cx.screen.left + (icon_x + icon_side / 2.0) as i32,
                        cx.screen.top + (y + icon_side / 2.0) as i32
                    )
                });
            }
            let icon = self.cache.cached(&app.id, icon_side as u32);
            if let Some(visual) = &icon
                && let Ok(brush) = cx.gfx.app_icon_brush(
                    &visual.icon,
                    icon_side as u32,
                    cx.look.light,
                    crate::tokens::icon_plates(),
                )
            {
                self.waiting.remove(&index);
                sheet::place(
                    cx,
                    &cells,
                    &brush.cast()?,
                    (icon_x, y, icon_side, icon_side),
                )?;
            } else {
                if icon.is_none() {
                    self.waiting.insert(index);
                    if self.asked.insert(index) {
                        missing.push(app.id.clone());
                    }
                }
                sheet::rounded(
                    cx,
                    &cells,
                    (icon_x, y, icon_side, icon_side),
                    icon_side * 0.225,
                    rgba(255, 255, 255, 50),
                )?;
            }
            let label = cx.gfx.text_brush_fitted(
                &app.name,
                cx.scale,
                12.0,
                false,
                Ink::Light,
                cell_w - cx.px(10.0),
            )?;
            sheet::label(
                cx,
                &cells,
                &label,
                x + (cell_w - label.width) / 2.0,
                y + icon_side + cx.px(6.0),
            )?;
            hits.push((
                Hit::new(x, y - cx.px(4.0), cell_w, icon_side + cx.px(28.0)),
                index,
            ));
        }
        strip.Children()?.InsertAtTop(&container)?;
        self.pages.insert(page, (container, hits));
        crate::helper::cache_icons(missing, icon_side as u32, self.window, ICONS_READY);
        Ok(())
    }

    /// The "Other" folder: a frosted tile with its first tools in a 2×2
    /// grid, as a macOS Launchpad folder.
    fn draw_folder(
        &self,
        cx: &Context,
        cells: &VisualCollection,
        (x, y, side): (f32, f32, f32),
        cell_w: f32,
    ) -> Result<()> {
        sheet::rounded(
            cx,
            cells,
            (x, y, side, side),
            side * 0.225,
            rgba(255, 255, 255, 56),
        )?;
        let gap = side * 0.1;
        let mini = (side - 3.0 * gap) / 2.0;
        for (slot, index) in self.folder_preview().into_iter().enumerate() {
            let Some(app) = self.apps.get(index) else {
                continue;
            };
            let Some(visual) = self.cache.cached(&app.id, mini as u32) else {
                continue;
            };
            let Ok(brush) = cx.gfx.app_icon_brush(
                &visual.icon,
                mini as u32,
                cx.look.light,
                crate::tokens::icon_plates(),
            ) else {
                continue;
            };
            let (row, column) = ((slot / 2) as f32, (slot % 2) as f32);
            sheet::place(
                cx,
                cells,
                &brush.cast()?,
                (
                    x + gap + column * (mini + gap),
                    y + gap + row * (mini + gap),
                    mini,
                    mini,
                ),
            )?;
        }
        let label = cx.gfx.text_brush_fitted(
            "Other",
            cx.scale,
            12.0,
            false,
            Ink::Light,
            cell_w - cx.px(10.0),
        )?;
        sheet::label(
            cx,
            cells,
            &label,
            x + (side - label.width) / 2.0,
            y + side + cx.px(6.0),
        )?;
        Ok(())
    }

    fn hits(&self) -> &[(Hit, usize)] {
        self.pages
            .get(&self.page)
            .map_or(&[], |(_, hits)| hits.as_slice())
    }

    fn wheel_step(&mut self, cx: &Context, delta: i16, horizontal: bool) -> Reply {
        let (previous, next) = (self.has_previous(), self.has_next());
        let step = self
            .swipe
            .wheel(i32::from(delta), horizontal, previous, next);
        if self.swipe.active() {
            self.wake = Some(paging::GESTURE_END_MS);
        }
        match step {
            Step::Turn(by) => self.turn(cx, by),
            Step::Follow(pull) => {
                self.follow(cx, pull);
                Reply::Nothing
            }
            Step::Ignore => Reply::Nothing,
        }
    }
}

impl Default for Launchpad {
    fn default() -> Self {
        Self::new()
    }
}

impl Sheet for Launchpad {
    fn size(&mut self, _cx: &Context) -> (f32, f32) {
        (0.0, 0.0)
    }

    fn glass_radius(&self) -> Option<f32> {
        None
    }

    fn opened(&mut self, hwnd: HWND) {
        self.window = hwnd.0 as isize;
    }

    fn build(&mut self, cx: &Context, layers: &VisualCollection) -> Result<()> {
        let c = &cx.gfx.compositor;
        let width = (cx.screen.right - cx.screen.left) as f32;
        let height = (cx.screen.bottom - cx.screen.top) as f32;
        self.width = width;

        // The blurred desktop, darkened as macOS dims its wallpaper; drawn
        // once and put back on every redraw.
        if self.backdrop.is_none() {
            let backdrop = c.CreateContainerVisual()?;
            backdrop.SetSize(Vector2::new(width, height))?;
            let children = backdrop.Children()?;
            for brush in [
                c.CreateHostBackdropBrush()?.cast::<CompositionBrush>()?,
                c.CreateColorBrushWithColor(rgba(10, 12, 18, 96))?.cast()?,
            ] {
                sheet::place(cx, &children, &brush, (0.0, 0.0, width, height))?;
            }
            self.backdrop = Some(backdrop);
        }
        if let Some(backdrop) = &self.backdrop {
            layers.InsertAtTop(backdrop)?;
        }

        // The search field.
        let field = (cx.px(240.0), cx.px(30.0));
        let field_x = (width - field.0) / 2.0;
        let field_y = cx.px(36.0);
        sheet::rounded(
            cx,
            layers,
            (field_x, field_y, field.0, field.1),
            cx.px(8.0),
            rgba(255, 255, 255, 40),
        )?;
        let glass = cx
            .gfx
            .glyph_brush(&[('\u{E721}', 1.0)], cx.scale * 0.8, Ink::Light)?;
        let icon_x = field_x + cx.px(9.0);
        sheet::label(
            cx,
            layers,
            &glass,
            icon_x,
            field_y + (field.1 - glass.height) / 2.0,
        )?;
        let (text, dim) = if self.query.is_empty() {
            ("Search", true)
        } else {
            (self.query.as_str(), false)
        };
        let typed = cx.text_ink(text, tokens::font::BODY, false, Ink::Light)?;
        let text_x = icon_x + glass.width + cx.px(6.0);
        let sprite = sheet::place(
            cx,
            layers,
            &typed.brush.cast()?,
            (
                text_x,
                field_y + (field.1 - typed.height) / 2.0,
                typed.width.min(field.0 - (text_x - field_x) - cx.px(8.0)),
                typed.height,
            ),
        )?;
        if dim {
            sprite.SetOpacity(0.6)?;
        }

        // The pages, drawn as they are first shown.
        if self.strip.is_none() {
            let strip = c.CreateContainerVisual()?;
            strip.SetSize(Vector2::new(width, height))?;
            self.strip = Some(strip);
            self.place_strip(0.0, false);
        }
        self.ensure_page(cx, self.page)?;
        if let Some(strip) = &self.strip {
            layers.InsertAtTop(strip)?;
        }

        // The page dots.
        self.dots.clear();
        let pages = self.pages();
        if pages > 1 {
            let dot = cx.px(7.0);
            let gap = cx.px(10.0);
            let total = pages as f32 * dot + (pages - 1) as f32 * gap;
            let y = height - cx.px(118.0);
            for index in 0..pages {
                let x = (width - total) / 2.0 + index as f32 * (dot + gap);
                let alpha = if index == self.page { 230 } else { 90 };
                sheet::rounded(
                    cx,
                    layers,
                    (x, y, dot, dot),
                    dot / 2.0,
                    rgba(255, 255, 255, alpha),
                )?;
                self.dots.push((
                    Hit::new(x - gap / 2.0, y - gap, dot + gap, dot + 2.0 * gap),
                    index,
                ));
            }
        }
        if self.leaving {
            Self::fade_out(cx, layers)?;
        } else {
            self.wake.get_or_insert(AHEAD_MS);
        }
        Ok(())
    }

    fn pointer_down(&mut self, _cx: &Context, x: f32, y: f32) -> Reply {
        if self.leaving {
            return Reply::Nothing;
        }
        self.press = Some((x, y));
        self.pressed_app = self
            .hits()
            .iter()
            .find(|(hit, index)| *index != FOLDER && hit.contains(x, y))
            .map(|&(_, index)| index);
        self.dragging = false;
        Reply::Nothing
    }

    fn pointer_move(&mut self, cx: &Context, x: f32, y: f32, pressed: bool) -> Reply {
        let Some((from_x, from_y)) = self.press else {
            return Reply::Nothing;
        };
        if !pressed || self.leaving {
            return Reply::Nothing;
        }
        // An app pressed and pulled leaves for the dock; a press on the
        // background drags the pages.
        if let Some(index) = self.pressed_app {
            if (x - from_x).hypot(y - from_y) >= cx.px(8.0) {
                return self.drag_out(cx, index);
            }
            return Reply::Nothing;
        }
        let moved = x - from_x;
        if !self.dragging && moved.abs() < cx.px(8.0) {
            return Reply::Nothing;
        }
        self.dragging = true;
        let pull = paging::resist(
            moved / self.width.max(1.0),
            self.has_previous(),
            self.has_next(),
        );
        self.follow(cx, pull);
        Reply::Nothing
    }

    fn pointer_up(&mut self, cx: &Context, x: f32, y: f32) -> Reply {
        self.pressed_app = None;
        if self.leaving {
            return Reply::Nothing;
        }
        let Some((from_x, _)) = self.press.take() else {
            return Reply::Nothing;
        };
        if std::mem::take(&mut self.dragging) {
            let by = paging::drag_end(x - from_x, self.width, self.has_previous(), self.has_next());
            return self.turn(cx, by);
        }
        if let Some((_, index)) = self.hits().iter().find(|(hit, _)| hit.contains(x, y)) {
            return self.launch(*index);
        }
        if let Some((_, page)) = self.dots.iter().find(|(hit, _)| hit.contains(x, y)) {
            let by = *page as i32 - self.page as i32;
            return self.turn(cx, by);
        }
        // A click on nothing closes it, as on a Mac.
        if y > cx.px(80.0) {
            return Reply::Close;
        }
        Reply::Nothing
    }

    fn wheel(&mut self, cx: &Context, delta: i16) -> Reply {
        self.wheel_step(cx, delta, false)
    }

    fn hwheel(&mut self, cx: &Context, delta: i16) -> Reply {
        self.wheel_step(cx, delta, true)
    }

    fn wake_after(&mut self) -> Option<u32> {
        self.wake.take()
    }

    fn wake(&mut self, cx: &Context) -> Reply {
        if self.leaving {
            return Reply::Close;
        }
        if self.swipe.active() {
            // The fingers stopped: turn or spring back.
            let by = self.swipe.end(self.has_previous(), self.has_next());
            return self.turn(cx, by);
        }
        // Quiet: draw the next page ahead, so turning to it is instant.
        if self.has_next() {
            let next = self.page + 1;
            if let Err(error) = self.ensure_page(cx, next) {
                muelle_shell::log::line(&format!("launchpad: página: {error:#}"));
            }
        }
        Reply::Nothing
    }

    fn message(&mut self, _cx: &Context, message: u32, _w: usize) -> Reply {
        if message != ICONS_READY || self.waiting.is_empty() {
            return Reply::Nothing;
        }
        // Draw again the pages that showed tiles for icons now on disk.
        let per_page = Self::per_page();
        let stale: Vec<usize> = self
            .pages
            .keys()
            .copied()
            .filter(|page| {
                self.shown
                    .iter()
                    .skip(page * per_page)
                    .take(per_page)
                    .any(|index| self.waiting.contains(index))
            })
            .collect();
        for page in stale {
            if let Some((container, _)) = self.pages.remove(&page)
                && let Some(strip) = &self.strip
                && let Ok(children) = strip.Children()
            {
                let _ = children.Remove(&container);
            }
        }
        Reply::Redraw
    }

    fn key(&mut self, cx: &Context, key: u16) -> Reply {
        match key {
            k if k == VK_ESCAPE.0 => {
                if self.query.is_empty() && self.in_folder {
                    self.in_folder = false;
                    self.filter();
                    Reply::Redraw
                } else if self.query.is_empty() {
                    Reply::Close
                } else {
                    self.query.clear();
                    self.filter();
                    Reply::Redraw
                }
            }
            k if k == VK_BACK.0 => {
                if self.query.pop().is_some() {
                    self.filter();
                    Reply::Redraw
                } else {
                    Reply::Nothing
                }
            }
            k if k == VK_RETURN.0 => match self.shown.get(self.page * Self::per_page()) {
                Some(&index) if !self.query.is_empty() => self.launch(index),
                _ => Reply::Nothing,
            },
            k if k == VK_RIGHT.0 || k == VK_DOWN.0 || k == VK_NEXT.0 => self.turn(cx, 1),
            k if k == VK_LEFT.0 || k == VK_UP.0 || k == VK_PRIOR.0 => self.turn(cx, -1),
            k if k == VK_HOME.0 => self.turn(cx, -(self.page as i32)),
            k if k == VK_END.0 => self.turn(cx, self.pages() as i32),
            _ => Reply::Nothing,
        }
    }

    fn query(&self) -> Option<&str> {
        Some(&self.query)
    }

    fn secondary(&mut self, cx: &Context, x: f32, y: f32) -> Reply {
        match self.hits().iter().find(|(hit, _)| hit.contains(x, y)) {
            Some(&(_, index)) if index != FOLDER => self.app_menu(cx, index, x, y),
            _ => Reply::Nothing,
        }
    }

    fn text(&mut self, _cx: &Context, typed: char) -> Reply {
        if self.query.chars().count() >= 64 {
            return Reply::Nothing;
        }
        self.query.push(typed);
        self.filter();
        Reply::Redraw
    }
}

/// The id an app has in the dock: its program when Launchpad knows it (as
/// the dock tracks running apps), otherwise Launchpad's own id.
fn dock_id(id: &str, program: Option<&str>) -> String {
    program.map_or_else(|| id.to_owned(), muelle_shell::tracker::normalize_id)
}
