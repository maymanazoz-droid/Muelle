//! The panel under the menu bar's desktop dots: every desktop by name, the
//! current one checked; a click goes to it. "New Desktop" adds one and
//! "Mission Control…" opens Task View.

use anyhow::Result;
use muelle_shell::{
    desktops::{self, Desktops},
    launcher,
};
use windows::UI::Composition::VisualCollection;

use crate::{
    panels::{link, separator, text_mid},
    sheet::{self, Context, Hit, Reply, Sheet},
    tokens,
};

const WIDTH: f32 = 240.0;
const ROW: f32 = 26.0;
const PAD: f32 = 8.0;

pub struct DesktopsPanel {
    desktops: Desktops,
    rows: Vec<Hit>,
    add: Option<Hit>,
    task_view: Option<Hit>,
    hovered: Option<usize>,
}

impl DesktopsPanel {
    #[must_use]
    pub fn new() -> Self {
        Self {
            desktops: desktops::read().unwrap_or_else(|| Desktops {
                names: vec!["Desktop 1".to_owned()],
                current: 0,
            }),
            rows: Vec::new(),
            add: None,
            task_view: None,
            hovered: None,
        }
    }
}

impl Default for DesktopsPanel {
    fn default() -> Self {
        Self::new()
    }
}

impl Sheet for DesktopsPanel {
    fn size(&mut self, cx: &Context) -> (f32, f32) {
        let rows = self.desktops.count() as f32 * ROW;
        (cx.px(WIDTH), cx.px(2.0 * PAD + rows + 9.0 + 2.0 * 24.0))
    }

    fn build(&mut self, cx: &Context, layers: &VisualCollection) -> Result<()> {
        self.rows.clear();
        let pad = cx.px(PAD);
        let width = cx.px(WIDTH) - 2.0 * pad;
        let mut y = pad;
        for (index, name) in self.desktops.names.iter().enumerate() {
            let row = Hit::new(pad, y, width, cx.px(ROW));
            if self.hovered == Some(index) {
                sheet::rounded(
                    cx,
                    layers,
                    (pad, y, width, cx.px(ROW)),
                    cx.px(6.0),
                    tokens::accent(),
                )?;
            }
            let middle = y + cx.px(ROW) / 2.0;
            if index == self.desktops.current {
                text_mid(
                    cx,
                    layers,
                    "✓",
                    tokens::font::BODY,
                    true,
                    pad + cx.px(8.0),
                    middle,
                    1.0,
                )?;
            }
            let label: String = name.chars().take(28).collect();
            text_mid(
                cx,
                layers,
                &label,
                tokens::font::BODY,
                index == self.desktops.current,
                pad + cx.px(26.0),
                middle,
                1.0,
            )?;
            self.rows.push(row);
            y += cx.px(ROW);
        }
        y += cx.px(4.0);
        separator(cx, layers, pad, y, width)?;
        y += cx.px(5.0);
        self.add = Some(link(cx, layers, "New Desktop", pad, y, width)?);
        y += cx.px(24.0);
        self.task_view = Some(link(cx, layers, "Mission Control…", pad, y, width)?);
        Ok(())
    }

    fn pointer_move(&mut self, _cx: &Context, x: f32, y: f32, _pressed: bool) -> Reply {
        let hovered = self.rows.iter().position(|row| row.contains(x, y));
        if hovered == self.hovered {
            return Reply::Nothing;
        }
        self.hovered = hovered;
        Reply::Redraw
    }

    fn pointer_up(&mut self, _cx: &Context, x: f32, y: f32) -> Reply {
        if let Some(index) = self.rows.iter().position(|row| row.contains(x, y)) {
            desktops::switch(self.desktops.current, index);
            return Reply::Close;
        }
        if self.add.is_some_and(|hit| hit.contains(x, y)) {
            desktops::add();
            return Reply::Close;
        }
        if self.task_view.is_some_and(|hit| hit.contains(x, y)) {
            launcher::open_task_view();
            return Reply::Close;
        }
        Reply::Nothing
    }
}
