//! Launchpad: every installed app in a full-screen grid over the blurred
//! desktop, with a search field that filters as you type and pages that turn
//! with the wheel, the arrow keys or a swipe.
//!
//! It exists only while it shows. The list of apps is kept for a few
//! minutes so that opening it again is quick; icons are read for the page
//! that shows (from Muelle's icon cache on disk after the first time) and
//! are released with the window.

use std::{
    collections::HashMap,
    sync::Mutex,
    time::{Duration, Instant},
};

use anyhow::Result;
use muelle_core::search;
use muelle_shell::{apps::App, icon_cache::IconCache, icons::IconImage};
use windows::{
    Foundation::TimeSpan,
    UI::Composition::{CompositionBrush, VisualCollection},
    Win32::UI::Input::KeyboardAndMouse::{
        VK_BACK, VK_END, VK_ESCAPE, VK_HOME, VK_LEFT, VK_NEXT, VK_PRIOR, VK_RETURN, VK_RIGHT,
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
    let apps = muelle_shell::apps::installed();
    *index = Some((Instant::now(), apps.clone()));
    apps
}

pub struct Launchpad {
    apps: Vec<App>,
    query: String,
    /// Indexes into `apps` that match the query, in the order shown.
    shown: Vec<usize>,
    page: usize,
    icons: HashMap<String, Option<IconImage>>,
    cache: IconCache,
    /// Where each app on the page is, and its index into `apps`.
    hits: Vec<(Hit, usize)>,
    dots: Vec<(Hit, usize)>,
    press: Option<(f32, f32)>,
    /// The direction of the last page turn, for its slide.
    turned: i32,
}

impl Launchpad {
    #[must_use]
    pub fn new() -> Self {
        let apps = apps();
        let shown = (0..apps.len()).collect();
        Self {
            apps,
            query: String::new(),
            shown,
            page: 0,
            icons: HashMap::new(),
            cache: IconCache::default(),
            hits: Vec::new(),
            dots: Vec::new(),
            press: None,
            turned: 0,
        }
    }

    fn per_page() -> usize {
        COLUMNS * ROWS
    }

    fn pages(&self) -> usize {
        self.shown.len().div_ceil(Self::per_page()).max(1)
    }

    fn filter(&mut self) {
        self.shown = search::rank(
            self.apps.iter().map(|app| app.name.as_str()),
            &self.query,
            usize::MAX,
        );
        self.page = 0;
        self.turned = 0;
    }

    fn turn(&mut self, by: i32) -> Reply {
        let target = (self.page as i32 + by).clamp(0, self.pages() as i32 - 1) as usize;
        if target == self.page {
            return Reply::Nothing;
        }
        self.turned = by.signum();
        self.page = target;
        Reply::Redraw
    }

    fn launch(&self, index: usize) -> Reply {
        if let Some(app) = self.apps.get(index)
            && let Err(error) = muelle_shell::launcher::open(&app.id)
        {
            eprintln!("muelle: launchpad: {error}");
        }
        Reply::Close
    }

    fn icon(&mut self, id: &str, side: u32) -> Option<IconImage> {
        if let Some(icon) = self.icons.get(id) {
            return icon.clone();
        }
        let icon = self.cache.get(id, side).ok().map(|visual| visual.icon);
        self.icons.insert(id.to_owned(), icon.clone());
        icon
    }
}

impl Sheet for Launchpad {
    fn size(&mut self, _cx: &Context) -> (f32, f32) {
        (0.0, 0.0)
    }

    fn glass_radius(&self) -> Option<f32> {
        None
    }

    fn build(&mut self, cx: &Context, layers: &VisualCollection) -> Result<()> {
        let c = &cx.gfx.compositor;
        let width = (cx.screen.right - cx.screen.left) as f32;
        let height = (cx.screen.bottom - cx.screen.top) as f32;
        // The blurred desktop, darkened as macOS dims its wallpaper.
        for brush in [
            c.CreateHostBackdropBrush()?.cast::<CompositionBrush>()?,
            c.CreateColorBrushWithColor(rgba(10, 12, 18, 96))?.cast()?,
        ] {
            sheet::place(cx, layers, &brush, (0.0, 0.0, width, height))?;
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

        // The page of apps.
        let page = c.CreateContainerVisual()?;
        page.SetSize(Vector2::new(width, height))?;
        let cells = page.Children()?;
        let top = field_y + field.1 + cx.px(40.0);
        let bottom = height - cx.px(150.0);
        let side_margin = width * 0.12;
        let cell_w = (width - 2.0 * side_margin) / COLUMNS as f32;
        let cell_h = ((bottom - top) / ROWS as f32).max(cx.px(90.0));
        let icon_side = cx
            .px(tokens::size::LAUNCHPAD_ICON)
            .min(cell_h - cx.px(30.0))
            .min(cell_w - cx.px(16.0))
            .max(cx.px(32.0));
        self.hits.clear();
        let start = self.page * Self::per_page();
        let on_page: Vec<usize> = self
            .shown
            .iter()
            .skip(start)
            .take(Self::per_page())
            .copied()
            .collect();
        for (slot, index) in on_page.into_iter().enumerate() {
            let (row, column) = (slot / COLUMNS, slot % COLUMNS);
            let x = side_margin + column as f32 * cell_w;
            let y = top + row as f32 * cell_h;
            let icon_x = x + (cell_w - icon_side) / 2.0;
            let id = self.apps[index].id.clone();
            let name = self.apps[index].name.clone();
            if let Some(icon) = self.icon(&id, icon_side as u32)
                && let Ok(brush) = cx.gfx.app_icon_brush(
                    &icon,
                    icon_side as u32,
                    cx.look.light,
                    crate::tokens::icon_plates(),
                )
            {
                sheet::place(
                    cx,
                    &cells,
                    &brush.cast()?,
                    (icon_x, y, icon_side, icon_side),
                )?;
            } else {
                sheet::rounded(
                    cx,
                    &cells,
                    (icon_x, y, icon_side, icon_side),
                    icon_side * 0.225,
                    rgba(255, 255, 255, 50),
                )?;
            }
            let label = cx.gfx.text_brush_fitted(
                &name,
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
            self.hits.push((
                Hit::new(x, y - cx.px(4.0), cell_w, icon_side + cx.px(28.0)),
                index,
            ));
        }
        layers.InsertAtTop(&page)?;
        if self.turned != 0 && muelle_shell::system::animations_enabled() {
            let slide = c.CreateVector3KeyFrameAnimation()?;
            slide.SetDuration(TimeSpan {
                Duration: 220 * 10_000,
            })?;
            slide.InsertKeyFrame(
                0.0,
                Vector3::new(self.turned as f32 * cx.px(120.0), 0.0, 0.0),
            )?;
            slide.InsertKeyFrameWithEasingFunction(
                1.0,
                Vector3::new(0.0, 0.0, 0.0),
                &c.CreateCubicBezierEasingFunction(
                    Vector2::new(0.16, 1.0),
                    Vector2::new(0.3, 1.0),
                )?,
            )?;
            page.StartAnimation(h!("Offset"), &slide)?;
            let fade = c.CreateScalarKeyFrameAnimation()?;
            fade.SetDuration(TimeSpan {
                Duration: 180 * 10_000,
            })?;
            fade.InsertKeyFrame(0.0, 0.2)?;
            fade.InsertKeyFrame(1.0, 1.0)?;
            page.StartAnimation(h!("Opacity"), &fade)?;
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
        Ok(())
    }

    fn pointer_down(&mut self, _cx: &Context, x: f32, y: f32) -> Reply {
        self.press = Some((x, y));
        Reply::Nothing
    }

    fn pointer_up(&mut self, cx: &Context, x: f32, y: f32) -> Reply {
        let Some((from_x, _)) = self.press.take() else {
            return Reply::Nothing;
        };
        // A swipe turns the page.
        let moved = x - from_x;
        if moved.abs() > cx.px(80.0) {
            return self.turn(if moved < 0.0 { 1 } else { -1 });
        }
        if let Some((_, index)) = self.hits.iter().find(|(hit, _)| hit.contains(x, y)) {
            return self.launch(*index);
        }
        if let Some((_, page)) = self.dots.iter().find(|(hit, _)| hit.contains(x, y)) {
            let by = *page as i32 - self.page as i32;
            return self.turn(by);
        }
        // A click on nothing closes it, as on a Mac.
        if y > cx.px(80.0) {
            return Reply::Close;
        }
        Reply::Nothing
    }

    fn wheel(&mut self, _cx: &Context, delta: i16) -> Reply {
        self.turn(if delta < 0 { 1 } else { -1 })
    }

    fn key(&mut self, _cx: &Context, key: u16) -> Reply {
        match key {
            k if k == VK_ESCAPE.0 => {
                if self.query.is_empty() {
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
            k if k == VK_RIGHT.0 || k == VK_NEXT.0 => self.turn(1),
            k if k == VK_LEFT.0 || k == VK_PRIOR.0 => self.turn(-1),
            k if k == VK_HOME.0 => self.turn(-(self.page as i32)),
            k if k == VK_END.0 => self.turn(self.pages() as i32),
            _ => Reply::Nothing,
        }
    }

    fn query(&self) -> Option<&str> {
        Some(&self.query)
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
