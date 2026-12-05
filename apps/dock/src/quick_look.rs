//! Quick Look: Space in File Explorer's file list shows a large preview of
//! the selected file over the middle of Explorer's window, with its name,
//! kind and size, as Finder's Quick Look does. Space or Esc closes it, and
//! Enter or "Open" opens the file. The preview is Explorer's own thumbnail
//! (a photo, a video frame, a document's first page) or the file's icon;
//! the sheet exists only while it shows.

use anyhow::Result;
use muelle_core::quick_look as layout;
use muelle_shell::{icons::IconImage, launcher};
use windows::{
    UI::Composition::VisualCollection,
    Win32::{
        Foundation::{HWND, POINT, RECT},
        UI::{
            Input::KeyboardAndMouse::{VK_ESCAPE, VK_RETURN, VK_SPACE},
            WindowsAndMessaging::GetWindowRect,
        },
    },
    core::Interface,
};

use crate::{
    sheet::{self, Context, Hit, Reply, Sheet},
    tokens,
};

/// The preview's largest size, logical pixels.
const MAX_WIDTH: f32 = 560.0;
const MAX_HEIGHT: f32 = 400.0;
/// The thumbnail asked of Explorer, physical pixels: enough for the
/// largest preview at 150% scaling.
const THUMBNAIL: u32 = 840;
const MIN_WIDTH: f32 = 300.0;
const PAD: f32 = 16.0;
const BUTTON_WIDTH: f32 = 96.0;
const BUTTON_HEIGHT: f32 = 26.0;

pub struct QuickLook {
    path: String,
    name: String,
    details: String,
    image: Option<IconImage>,
    open: Option<Hit>,
    hovered: bool,
}

impl QuickLook {
    /// The preview of what is selected in `explorer`, or `None` when
    /// nothing is.
    #[must_use]
    pub fn new(explorer: isize) -> Option<Self> {
        let (path, item) = muelle_shell::quick_look::selected_in(explorer)?;
        let metadata = std::fs::metadata(&path).ok();
        let folder = metadata.as_ref().is_some_and(std::fs::Metadata::is_dir);
        let bytes = metadata
            .as_ref()
            .filter(|metadata| metadata.is_file())
            .map(std::fs::Metadata::len);
        Some(Self {
            name: layout::file_name(&path).chars().take(60).collect(),
            details: layout::details(&path, bytes, folder),
            image: muelle_shell::quick_look::preview(&item, THUMBNAIL),
            path,
            open: None,
            hovered: false,
        })
    }

    /// The preview's size on this display, physical pixels.
    fn picture(&self, cx: &Context) -> (f32, f32) {
        self.image.as_ref().map_or((0.0, 0.0), |image| {
            layout::fit(
                image.width as f32,
                image.height as f32,
                cx.px(MAX_WIDTH),
                cx.px(MAX_HEIGHT),
            )
        })
    }

    fn open_file(&self) -> Reply {
        if let Err(error) = launcher::open(&self.path) {
            muelle_shell::log::line(&format!("vista rápida: {error}"));
        }
        Reply::Close
    }
}

/// Where the sheet goes: the middle of Explorer's window.
#[must_use]
pub fn anchor(explorer: isize) -> Option<POINT> {
    let mut rect = RECT::default();
    // SAFETY: Reads a window's rectangle into a local.
    unsafe { GetWindowRect(HWND(explorer as *mut _), &mut rect) }.ok()?;
    Some(POINT {
        x: (rect.left + rect.right) / 2,
        y: (rect.top + rect.bottom) / 2,
    })
}

impl Sheet for QuickLook {
    fn size(&mut self, cx: &Context) -> (f32, f32) {
        let (width, height) = self.picture(cx);
        let pad = cx.px(PAD);
        let text = cx.px(12.0 + 20.0 + 18.0 + 12.0 + BUTTON_HEIGHT);
        (
            width.max(cx.px(MIN_WIDTH)) + 2.0 * pad,
            pad + height + text + pad,
        )
    }

    fn build(&mut self, cx: &Context, layers: &VisualCollection) -> Result<()> {
        let pad = cx.px(PAD);
        let (sheet_width, _) = self.size(cx);
        let (width, height) = self.picture(cx);
        if let Some(image) = &self.image
            && width > 0.0
        {
            let brush = cx.gfx.picture_brush(image, width as u32, height as u32)?;
            let x = ((sheet_width - width) / 2.0).round();
            sheet::place(cx, layers, &brush.cast()?, (x, pad, width, height))?;
        }
        let mut y = pad + height + cx.px(12.0);
        let centred = |text: &str, size: f32, bold: bool, y: f32, opacity: f32| -> Result<()> {
            let brush = cx.text(text, size, bold)?;
            let x = ((sheet_width - brush.width) / 2.0).max(pad).round();
            let sprite = sheet::place(
                cx,
                layers,
                &brush.brush.cast()?,
                (x, y, brush.width.min(sheet_width - 2.0 * pad), brush.height),
            )?;
            if opacity < 1.0 {
                sprite.SetOpacity(opacity)?;
            }
            Ok(())
        };
        centred(&self.name, tokens::font::BODY, true, y, 1.0)?;
        y += cx.px(20.0);
        if !self.details.is_empty() {
            centred(&self.details, tokens::font::SMALL, false, y, 0.6)?;
        }
        y += cx.px(18.0 + 12.0);

        let (button_width, button_height) = (cx.px(BUTTON_WIDTH), cx.px(BUTTON_HEIGHT));
        let x = ((sheet_width - button_width) / 2.0).round();
        let fill = match (cx.look.light, self.hovered) {
            (true, false) => tokens::rgba(0, 0, 0, 20),
            (true, true) => tokens::rgba(0, 0, 0, 36),
            (false, false) => tokens::rgba(255, 255, 255, 28),
            (false, true) => tokens::rgba(255, 255, 255, 46),
        };
        sheet::rounded(
            cx,
            layers,
            (x, y, button_width, button_height),
            cx.px(7.0),
            fill,
        )?;
        let label = cx.text("Open", tokens::font::BODY, false)?;
        sheet::place(
            cx,
            layers,
            &label.brush.cast()?,
            (
                (x + (button_width - label.width) / 2.0).round(),
                (y + (button_height - label.height) / 2.0).round(),
                label.width,
                label.height,
            ),
        )?;
        self.open = Some(Hit::new(x, y, button_width, button_height));
        Ok(())
    }

    fn pointer_move(&mut self, _cx: &Context, x: f32, y: f32, _pressed: bool) -> Reply {
        let hovered = self.open.is_some_and(|hit| hit.contains(x, y));
        if hovered == self.hovered {
            return Reply::Nothing;
        }
        self.hovered = hovered;
        Reply::Redraw
    }

    fn pointer_up(&mut self, _cx: &Context, x: f32, y: f32) -> Reply {
        if self.open.is_some_and(|hit| hit.contains(x, y)) {
            return self.open_file();
        }
        Reply::Nothing
    }

    fn key(&mut self, _cx: &Context, key: u16) -> Reply {
        match key {
            k if k == VK_ESCAPE.0 || k == VK_SPACE.0 => Reply::Close,
            k if k == VK_RETURN.0 => self.open_file(),
            _ => Reply::Nothing,
        }
    }
}
