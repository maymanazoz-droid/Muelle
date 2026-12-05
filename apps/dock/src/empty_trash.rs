//! "Are you sure you want to permanently erase the items in the Trash?":
//! Muelle's own question before Empty Trash, as Finder asks it, instead of
//! Windows' dialog. Cancel is the default (Esc), Empty Trash erases (Enter).
//! Windows' dialog had no owner, so the shell parented it to the desktop,
//! which fills the screen: the dock and the menu bar took it for a
//! full-screen app and hid while it showed. This sheet is the dock's own,
//! and the erase that follows asks Windows nothing more.

use anyhow::Result;
use windows::{
    UI::Composition::VisualCollection,
    Win32::UI::Input::KeyboardAndMouse::{VK_ESCAPE, VK_RETURN},
    core::Interface,
};

use crate::{
    sheet::{self, Context, Hit, Reply, Sheet},
    tokens,
};

const WIDTH: f32 = 420.0;
const PAD: f32 = 20.0;
const BUTTON_WIDTH: f32 = 112.0;
const BUTTON_HEIGHT: f32 = 28.0;
const TITLE: &str = "Are you sure you want to permanently erase the items in the Trash?";
const NOTE: &str = "You can't undo this action.";

#[derive(Clone, Copy, PartialEq)]
enum Button {
    Cancel,
    Empty,
}

pub struct EmptyTrash {
    items: u64,
    buttons: Vec<(Hit, Button)>,
    hovered: Option<Button>,
    /// Set by Empty Trash: the dock starts the erase once the sheet closed.
    confirmed: bool,
}

impl EmptyTrash {
    #[must_use]
    pub fn new(items: u64) -> Self {
        Self {
            items,
            buttons: Vec::new(),
            hovered: None,
            confirmed: false,
        }
    }

    /// Whether the user chose Empty Trash.
    #[must_use]
    pub fn confirmed(&self) -> bool {
        self.confirmed
    }

    fn choose(&mut self, button: Button) -> Reply {
        self.confirmed = button == Button::Empty;
        Reply::Close
    }

    fn at(&self, x: f32, y: f32) -> Option<Button> {
        self.buttons
            .iter()
            .find(|(hit, _)| hit.contains(x, y))
            .map(|&(_, button)| button)
    }
}

/// "1 item" or "12 items" in the Trash, then the warning.
#[must_use]
pub fn note(items: u64) -> String {
    match items {
        0 => NOTE.to_owned(),
        1 => format!("1 item will be erased. {NOTE}"),
        n => format!("{n} items will be erased. {NOTE}"),
    }
}

impl Sheet for EmptyTrash {
    fn size(&mut self, cx: &Context) -> (f32, f32) {
        (
            cx.px(WIDTH),
            cx.px(PAD + 40.0 + 12.0 + 40.0 + 18.0 + 20.0 + BUTTON_HEIGHT + PAD),
        )
    }

    fn build(&mut self, cx: &Context, layers: &VisualCollection) -> Result<()> {
        let width = cx.px(WIDTH);
        let pad = cx.px(PAD);
        let mut y = pad;

        let glyph = cx
            .gfx
            .glyph_brush(&[('\u{E74D}', 1.0)], cx.scale * 2.2, cx.ink())?;
        sheet::label(cx, layers, &glyph, (width - glyph.width) / 2.0, y)?;
        y += cx.px(40.0 + 12.0);

        // The question on two lines, split near its middle as Finder does.
        let words: Vec<&str> = TITLE.split(' ').collect();
        let half = words.len().div_ceil(2);
        for line in [words[..half].join(" "), words[half..].join(" ")] {
            let brush = cx.text(&line, tokens::font::BODY, true)?;
            let x = ((width - brush.width) / 2.0).max(pad);
            sheet::place(
                cx,
                layers,
                &brush.brush.cast()?,
                (x, y, brush.width.min(width - 2.0 * pad), brush.height),
            )?;
            y += cx.px(20.0);
        }
        let note = cx.text(&note(self.items), tokens::font::SMALL, false)?;
        let sprite = sheet::place(
            cx,
            layers,
            &note.brush.cast()?,
            (
                ((width - note.width) / 2.0).max(pad),
                y + cx.px(2.0),
                note.width.min(width - 2.0 * pad),
                note.height,
            ),
        )?;
        sprite.SetOpacity(0.65)?;
        y += cx.px(18.0 + 20.0);

        let (button_width, button_height) = (cx.px(BUTTON_WIDTH), cx.px(BUTTON_HEIGHT));
        let gap = cx.px(12.0);
        let left = (width - 2.0 * button_width - gap) / 2.0;
        self.buttons.clear();
        for (slot, (button, text)) in [(Button::Cancel, "Cancel"), (Button::Empty, "Empty Trash")]
            .into_iter()
            .enumerate()
        {
            let x = left + slot as f32 * (button_width + gap);
            let hovered = self.hovered == Some(button);
            let fill = match (button, cx.look.light, hovered) {
                (Button::Empty, _, false) => tokens::accent(),
                (Button::Empty, _, true) => {
                    let mut color = tokens::accent();
                    color.A = 220;
                    color
                }
                (Button::Cancel, true, false) => tokens::rgba(0, 0, 0, 20),
                (Button::Cancel, true, true) => tokens::rgba(0, 0, 0, 36),
                (Button::Cancel, false, false) => tokens::rgba(255, 255, 255, 28),
                (Button::Cancel, false, true) => tokens::rgba(255, 255, 255, 46),
            };
            sheet::rounded(
                cx,
                layers,
                (x, y, button_width, button_height),
                cx.px(7.0),
                fill,
            )?;
            let label = if button == Button::Empty {
                cx.text_ink(text, tokens::font::BODY, false, crate::gfx::Ink::Light)?
            } else {
                cx.text(text, tokens::font::BODY, false)?
            };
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
            self.buttons
                .push((Hit::new(x, y, button_width, button_height), button));
        }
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
        match self.at(x, y) {
            Some(button) => self.choose(button),
            None => Reply::Nothing,
        }
    }

    fn key(&mut self, _cx: &Context, key: u16) -> Reply {
        match key {
            k if k == VK_ESCAPE.0 => self.choose(Button::Cancel),
            k if k == VK_RETURN.0 => self.choose(Button::Empty),
            _ => Reply::Nothing,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_note_counts_the_items() {
        assert_eq!(note(0), "You can't undo this action.");
        assert!(note(1).starts_with("1 item will"));
        assert!(note(12).starts_with("12 items will"));
    }

    #[test]
    fn escape_cancels_and_enter_empties() {
        let mut sheet = EmptyTrash::new(3);
        assert!(matches!(sheet.choose(Button::Cancel), Reply::Close));
        assert!(!sheet.confirmed());
        assert!(matches!(sheet.choose(Button::Empty), Reply::Close));
        assert!(sheet.confirmed());
    }
}
