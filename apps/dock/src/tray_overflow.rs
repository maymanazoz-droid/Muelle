//! The menu bar's chevron popover: the notification icons Windows hides
//! (the taskbar's "^"), which the menu bar cannot show otherwise since the
//! taskbar is hidden. A click is the app's own click, a right-click its own
//! menu (so Quit is there), and Alt+click shows the icon in the menu bar,
//! as dragging it to the taskbar does on Windows.

use anyhow::Result;
use windows::{
    UI::Composition::VisualCollection,
    Win32::UI::Input::KeyboardAndMouse::{GetKeyState, VK_MENU},
    core::Interface,
};

use crate::{
    panels::text_mid,
    sheet::{self, Context, Hit, Reply, Sheet},
    tokens, tray,
};

const COLUMNS: usize = 6;
const CELL: f32 = 34.0;
const ICON: f32 = 18.0;
const PAD: f32 = 8.0;
const FOOTER: f32 = 24.0;
const EMPTY_WIDTH: f32 = 220.0;
const HINT: &str = "Alt-click: show in menu bar";
const EMPTY: &str = "No hidden icons";

pub struct TrayOverflow {
    icons: Vec<tray::Icon>,
    cells: Vec<Hit>,
    hovered: Option<usize>,
}

impl TrayOverflow {
    #[must_use]
    pub fn new(snapshot: &tray::Snapshot) -> Self {
        sheet::trace(|| {
            format!(
                "bandeja: desbordamiento con {} iconos",
                snapshot.hidden().len()
            )
        });
        Self {
            icons: snapshot.hidden().to_vec(),
            cells: Vec::new(),
            hovered: None,
        }
    }

    fn columns(&self) -> usize {
        self.icons.len().clamp(1, COLUMNS)
    }

    fn at(&self, x: f32, y: f32) -> Option<usize> {
        self.cells.iter().position(|cell| cell.contains(x, y))
    }
}

/// The popover's size in logical pixels for `count` icons.
#[must_use]
pub fn logical_size(count: usize) -> (f32, f32) {
    if count == 0 {
        return (EMPTY_WIDTH, 2.0 * PAD + FOOTER);
    }
    let columns = count.min(COLUMNS);
    let rows = count.div_ceil(COLUMNS);
    let grid = columns as f32 * CELL;
    (
        (2.0 * PAD + grid).max(EMPTY_WIDTH),
        2.0 * PAD + rows as f32 * CELL + FOOTER,
    )
}

impl Sheet for TrayOverflow {
    fn size(&mut self, cx: &Context) -> (f32, f32) {
        let (width, height) = logical_size(self.icons.len());
        (cx.px(width), cx.px(height))
    }

    fn grows(&self) -> bool {
        false
    }

    fn build(&mut self, cx: &Context, layers: &VisualCollection) -> Result<()> {
        self.cells.clear();
        let pad = cx.px(PAD);
        let cell = cx.px(CELL);
        let icon = cx.px(ICON);
        let (width, _) = logical_size(self.icons.len());
        let width = cx.px(width);
        let grid = self.columns() as f32 * cell;
        let left = (width - grid) / 2.0;
        for (index, item) in self.icons.iter().enumerate() {
            let (column, row) = (index % COLUMNS, index / COLUMNS);
            let (x, y) = (left + column as f32 * cell, pad + row as f32 * cell);
            if self.hovered == Some(index) {
                let fill = if cx.look.light {
                    tokens::rgba(0, 0, 0, 26)
                } else {
                    tokens::rgba(255, 255, 255, 34)
                };
                sheet::rounded(cx, layers, (x, y, cell, cell), cx.px(7.0), fill)?;
            }
            let brush = cx.gfx.icon_brush(&item.image, icon as u32)?;
            sheet::place(
                cx,
                layers,
                &brush.cast()?,
                (
                    (x + (cell - icon) / 2.0).round(),
                    (y + (cell - icon) / 2.0).round(),
                    icon,
                    icon,
                ),
            )?;
            self.cells.push(Hit::new(x, y, cell, cell));
        }
        let rows = self.icons.len().div_ceil(COLUMNS) as f32;
        let middle = pad + rows * cell + cx.px(FOOTER) / 2.0;
        let (text, opacity) = match self.hovered.and_then(|index| self.icons.get(index)) {
            Some(item) => (item.name.as_str(), 1.0),
            None if self.icons.is_empty() => (EMPTY, 0.6),
            None => (HINT, 0.6),
        };
        let shown: String = text.chars().take(44).collect();
        text_mid(
            cx,
            layers,
            &shown,
            tokens::font::SMALL,
            false,
            pad + cx.px(4.0),
            middle,
            opacity,
        )?;
        Ok(())
    }

    fn pointer_move(&mut self, _cx: &Context, x: f32, y: f32, _pressed: bool) -> Reply {
        let hovered = self.at(x, y);
        if hovered == self.hovered {
            return Reply::Nothing;
        }
        self.hovered = hovered;
        Reply::Redraw
    }

    fn pointer_up(&mut self, _cx: &Context, x: f32, y: f32) -> Reply {
        let Some(index) = self.at(x, y) else {
            return Reply::Nothing;
        };
        let id = self.icons[index].id;
        // SAFETY: Reads the key state of this thread's input.
        if unsafe { GetKeyState(i32::from(VK_MENU.0)) } < 0 {
            crate::app::tray_promote(id, true);
            self.icons.remove(index);
            self.hovered = None;
            return if self.icons.is_empty() {
                Reply::Close
            } else {
                Reply::Redraw
            };
        }
        sheet::trace(|| "bandeja: clic en un icono oculto".to_owned());
        crate::app::tray_invoke(id, false);
        Reply::Close
    }

    fn secondary(&mut self, _cx: &Context, x: f32, y: f32) -> Reply {
        let Some(index) = self.at(x, y) else {
            return Reply::Nothing;
        };
        crate::app::tray_invoke(self.icons[index].id, true);
        Reply::Close
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_grid_wraps_after_six_icons_and_never_gets_narrow() {
        assert_eq!(logical_size(0).0, EMPTY_WIDTH);
        let (one, _) = logical_size(1);
        let (six, short) = logical_size(6);
        let (seven, tall) = logical_size(7);
        assert_eq!(one, EMPTY_WIDTH);
        assert_eq!(six, seven);
        assert!(tall > short);
        assert_eq!(six, 2.0 * PAD + 6.0 * CELL);
    }
}
