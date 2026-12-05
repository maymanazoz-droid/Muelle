//! Spotlight: a search field in the upper middle of the display that finds
//! apps, system settings and answers to arithmetic as you type, and hands
//! anything else to Windows' file search. It exists only while it shows.

use std::collections::HashMap;

use anyhow::Result;
use muelle_core::{calc, search};
use muelle_shell::{apps::App, icon_cache::IconCache, icons::IconImage, launcher};
use windows::{
    UI::Composition::VisualCollection,
    Win32::UI::Input::KeyboardAndMouse::{VK_BACK, VK_DOWN, VK_ESCAPE, VK_RETURN, VK_TAB, VK_UP},
    core::Interface,
};

use crate::{
    gfx::{Ink, Symbol},
    launchpad,
    sheet::{self, Context, Hit, Reply, Sheet},
    tokens::{self, rgba},
};

/// System settings Spotlight finds, by the names a Mac user would type, and
/// the Windows Settings pages they open.
pub const SETTINGS: &[(&str, &str)] = &[
    ("Wi-Fi", "ms-settings:network-wifi"),
    ("Network", "ms-settings:network"),
    ("VPN", "ms-settings:network-vpn"),
    ("Bluetooth", "ms-settings:bluetooth"),
    ("Displays", "ms-settings:display"),
    ("Night Shift", "ms-settings:nightlight"),
    ("Sound", "ms-settings:sound"),
    ("Notifications", "ms-settings:notifications"),
    ("Focus", "ms-settings:quiethours"),
    ("Battery", "ms-settings:batterysaver"),
    ("Energy Saver", "ms-settings:powersleep"),
    ("Wallpaper", "ms-settings:personalization-background"),
    ("Appearance", "ms-settings:colors"),
    ("Desktop & Dock", "ms-settings:taskbar"),
    ("Multitasking", "ms-settings:multitasking"),
    ("Keyboard", "ms-settings:keyboard"),
    ("Mouse", "ms-settings:mousetouchpad"),
    ("Trackpad", "ms-settings:devices-touchpad"),
    ("Printers & Scanners", "ms-settings:printers"),
    ("Applications", "ms-settings:appsfeatures"),
    ("Login Items", "ms-settings:startupapps"),
    ("Default Apps", "ms-settings:defaultapps"),
    ("Accessibility", "ms-settings:easeofaccess"),
    ("Privacy & Security", "ms-settings:privacy"),
    ("Software Update", "ms-settings:windowsupdate"),
    ("Date & Time", "ms-settings:dateandtime"),
    ("Language & Region", "ms-settings:regionlanguage"),
    ("Storage", "ms-settings:storagesense"),
    ("About This PC", "ms-settings:about"),
    ("Users & Groups", "ms-settings:otherusers"),
    ("Touch ID & Password", "ms-settings:signinoptions"),
    ("System Settings", "ms-settings:"),
];

const APP_ROWS: usize = 6;
const SETTING_ROWS: usize = 3;
const FIELD_HEIGHT: f32 = 52.0;
const HEADER_HEIGHT: f32 = 22.0;

#[derive(Clone, Debug, PartialEq)]
enum Row {
    Header(&'static str),
    Answer(String),
    App(usize),
    Setting(usize),
    Files,
}

impl Row {
    fn height(&self) -> f32 {
        match self {
            Self::Header(_) => HEADER_HEIGHT,
            _ => tokens::size::SPOTLIGHT_ROW,
        }
    }
}

pub struct Spotlight {
    apps: Vec<App>,
    query: String,
    rows: Vec<Row>,
    /// Index into `rows` of the highlighted result.
    selected: Option<usize>,
    hits: Vec<(Hit, usize)>,
    icons: HashMap<String, Option<IconImage>>,
    cache: IconCache,
}

impl Spotlight {
    #[must_use]
    pub fn new() -> Self {
        Self {
            apps: launchpad::apps(),
            query: String::new(),
            rows: Vec::new(),
            selected: None,
            hits: Vec::new(),
            icons: HashMap::new(),
            cache: IconCache::default(),
        }
    }

    fn filter(&mut self) {
        self.rows = results(&self.query, self.apps.iter().map(|app| app.name.as_str()));
        self.selected = self
            .rows
            .iter()
            .position(|row| !matches!(row, Row::Header(_)));
    }

    fn step(&mut self, by: i32) -> Reply {
        let actionable: Vec<usize> = (0..self.rows.len())
            .filter(|&index| !matches!(self.rows[index], Row::Header(_)))
            .collect();
        let Some(current) = self
            .selected
            .and_then(|selected| actionable.iter().position(|&index| index == selected))
        else {
            return Reply::Nothing;
        };
        let next = (current as i32 + by).clamp(0, actionable.len() as i32 - 1) as usize;
        self.selected = Some(actionable[next]);
        Reply::Redraw
    }

    fn activate(&self, index: usize) -> Reply {
        let outcome = match self.rows.get(index) {
            Some(Row::Answer(answer)) => {
                muelle_shell::clipboard::set_text(answer);
                Ok(())
            }
            Some(Row::App(app)) => launcher::open(&self.apps[*app].id),
            Some(Row::Setting(setting)) => launcher::open(SETTINGS[*setting].1),
            Some(Row::Files) => launcher::open(&files_uri(&self.query)),
            Some(Row::Header(_)) | None => return Reply::Nothing,
        };
        if let Err(error) = outcome {
            muelle_shell::log::line(&format!("spotlight: {error}"));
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

    fn width(cx: &Context) -> f32 {
        let screen = (cx.screen.right - cx.screen.left) as f32;
        cx.px(tokens::size::SPOTLIGHT_WIDTH)
            .min(screen - cx.px(40.0))
    }
}

impl Default for Spotlight {
    fn default() -> Self {
        Self::new()
    }
}

/// What Spotlight lists for `query`: the answer to a sum, the best apps,
/// the best settings, then a search of the files.
fn results<'a>(query: &str, apps: impl IntoIterator<Item = &'a str>) -> Vec<Row> {
    let query = query.trim();
    let mut rows = Vec::new();
    if query.is_empty() {
        return rows;
    }
    if let Some(answer) = answer(query) {
        rows.push(Row::Header("Calculator"));
        rows.push(Row::Answer(answer));
    }
    let apps = search::rank(apps, query, APP_ROWS);
    if !apps.is_empty() {
        rows.push(Row::Header("Applications"));
        rows.extend(apps.into_iter().map(Row::App));
    }
    let settings = search::rank(SETTINGS.iter().map(|(name, _)| *name), query, SETTING_ROWS);
    if !settings.is_empty() {
        rows.push(Row::Header("System Settings"));
        rows.extend(settings.into_iter().map(Row::Setting));
    }
    rows.push(Row::Header("Files"));
    rows.push(Row::Files);
    rows
}

/// The calculator's answer, when `query` is a sum and not just a number.
fn answer(query: &str) -> Option<String> {
    let is_sum = query.chars().any(|c| c.is_ascii_digit())
        && query.parse::<f64>().is_err()
        && query
            .chars()
            .any(|c| "+-*/^%x×÷()".contains(c) || c.is_alphabetic());
    if !is_sum {
        return None;
    }
    calc::evaluate(query).map(calc::format)
}

/// Windows' file search for `query`, in Explorer.
fn files_uri(query: &str) -> String {
    let mut uri = String::from("search-ms:query=");
    for byte in query.trim().bytes() {
        if byte.is_ascii_alphanumeric() || b"-_.~".contains(&byte) {
            uri.push(byte as char);
        } else {
            uri.push_str(&format!("%{byte:02X}"));
        }
    }
    uri
}

impl Sheet for Spotlight {
    fn size(&mut self, cx: &Context) -> (f32, f32) {
        let rows: f32 = self.rows.iter().map(Row::height).sum();
        let list = if self.rows.is_empty() {
            0.0
        } else {
            rows + 12.0
        };
        (Self::width(cx), cx.px(FIELD_HEIGHT + list))
    }

    fn glass_radius(&self) -> Option<f32> {
        Some(tokens::size::SPOTLIGHT_RADIUS)
    }

    fn build(&mut self, cx: &Context, layers: &VisualCollection) -> Result<()> {
        self.hits.clear();
        let width = Self::width(cx);
        let pad = cx.px(16.0);
        let field = cx.px(FIELD_HEIGHT);

        // The field: a magnifier, then what was typed or the prompt.
        let glass = cx
            .gfx
            .symbol_brush(Symbol::Search, cx.scale * 1.3, cx.ink())?;
        sheet::label(cx, layers, &glass, pad, (field - glass.height) / 2.0)?;
        let (text, dim) = if self.query.is_empty() {
            ("Spotlight Search", true)
        } else {
            (self.query.as_str(), false)
        };
        let typed = cx.text(text, tokens::font::SEARCH, false)?;
        let text_x = pad + glass.width + cx.px(12.0);
        let sprite = sheet::place(
            cx,
            layers,
            &typed.brush.cast()?,
            (
                text_x,
                (field - typed.height) / 2.0,
                typed.width.min(width - text_x - pad),
                typed.height,
            ),
        )?;
        if dim {
            sprite.SetOpacity(0.45)?;
        }
        if self.rows.is_empty() {
            return Ok(());
        }

        sheet::rounded(
            cx,
            layers,
            (0.0, field, width, cx.px(1.0).max(1.0)),
            0.0,
            tokens::separator(cx.look.light),
        )?;
        let mut y = field + cx.px(6.0);
        let icon_side = cx.px(26.0);
        let rows = self.rows.clone();
        for (index, row) in rows.iter().enumerate() {
            let height = cx.px(row.height());
            let selected = self.selected == Some(index);
            if selected {
                sheet::rounded(
                    cx,
                    layers,
                    (cx.px(6.0), y, width - cx.px(12.0), height),
                    cx.px(8.0),
                    tokens::accent(),
                )?;
            }
            let ink = if selected { Ink::Light } else { cx.ink() };
            let middle = y + height / 2.0;
            let icon_x = pad;
            let name_x = pad + icon_side + cx.px(12.0);
            let (name, kind) = match row {
                Row::Header(title) => {
                    let brush = cx.text(title, tokens::font::SMALL, true)?;
                    sheet::place(
                        cx,
                        layers,
                        &brush.brush.cast()?,
                        (pad, middle - brush.height / 2.0, brush.width, brush.height),
                    )?
                    .SetOpacity(0.5)?;
                    y += height;
                    continue;
                }
                Row::Answer(answer) => {
                    glyph(cx, layers, '\u{E8EF}', ink, (icon_x, middle, icon_side))?;
                    (format!("= {answer}"), "Copy")
                }
                Row::App(app) => {
                    let id = self.apps[*app].id.clone();
                    let side = icon_side as u32;
                    if let Some(icon) = self.icon(&id, side)
                        && let Ok(brush) = cx.gfx.icon_brush(&icon, side)
                    {
                        sheet::place(
                            cx,
                            layers,
                            &brush.cast()?,
                            (icon_x, middle - icon_side / 2.0, icon_side, icon_side),
                        )?;
                    } else {
                        sheet::rounded(
                            cx,
                            layers,
                            (icon_x, middle - icon_side / 2.0, icon_side, icon_side),
                            icon_side * 0.225,
                            rgba(128, 128, 128, 80),
                        )?;
                    }
                    (self.apps[*app].name.clone(), "Application")
                }
                Row::Setting(setting) => {
                    glyph(cx, layers, '\u{E713}', ink, (icon_x, middle, icon_side))?;
                    (SETTINGS[*setting].0.to_owned(), "System Settings")
                }
                Row::Files => {
                    glyph(cx, layers, '\u{E8B7}', ink, (icon_x, middle, icon_side))?;
                    (
                        format!("Search Files for \u{201C}{}\u{201D}", self.query.trim()),
                        "Explorer",
                    )
                }
            };
            let kind_brush = cx.text_ink(kind, tokens::font::SMALL, false, ink)?;
            let kind_x = width - pad - kind_brush.width;
            sheet::place(
                cx,
                layers,
                &kind_brush.brush.cast()?,
                (
                    kind_x,
                    middle - kind_brush.height / 2.0,
                    kind_brush.width,
                    kind_brush.height,
                ),
            )?
            .SetOpacity(if selected { 0.85 } else { 0.5 })?;
            let label = cx.gfx.text_brush_fitted(
                &name,
                cx.scale,
                tokens::font::BODY + 1.0,
                false,
                ink,
                kind_x - name_x - cx.px(12.0),
            )?;
            sheet::label(cx, layers, &label, name_x, middle - label.height / 2.0)?;
            self.hits.push((Hit::new(0.0, y, width, height), index));
            y += height;
        }
        Ok(())
    }

    fn pointer_move(&mut self, _cx: &Context, x: f32, y: f32, _pressed: bool) -> Reply {
        let hovered = self
            .hits
            .iter()
            .find(|(hit, _)| hit.contains(x, y))
            .map(|(_, index)| *index);
        if hovered.is_some() && hovered != self.selected {
            self.selected = hovered;
            return Reply::Redraw;
        }
        Reply::Nothing
    }

    fn pointer_up(&mut self, _cx: &Context, x: f32, y: f32) -> Reply {
        match self.hits.iter().find(|(hit, _)| hit.contains(x, y)) {
            Some((_, index)) => self.activate(*index),
            None => Reply::Nothing,
        }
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
            k if k == VK_RETURN.0 => self
                .selected
                .map_or(Reply::Nothing, |index| self.activate(index)),
            k if k == VK_DOWN.0 || k == VK_TAB.0 => self.step(1),
            k if k == VK_UP.0 => self.step(-1),
            _ => Reply::Nothing,
        }
    }

    fn query(&self) -> Option<&str> {
        Some(&self.query)
    }

    fn text(&mut self, _cx: &Context, typed: char) -> Reply {
        if self.query.chars().count() >= 80 {
            return Reply::Nothing;
        }
        self.query.push(typed);
        self.filter();
        Reply::Redraw
    }
}

/// A Segoe Fluent glyph centred on `(x + side / 2, middle)`.
fn glyph(
    cx: &Context,
    layers: &VisualCollection,
    symbol: char,
    ink: Ink,
    (x, middle, side): (f32, f32, f32),
) -> Result<()> {
    let brush = cx.gfx.glyph_brush(&[(symbol, 1.0)], cx.scale, ink)?;
    sheet::place(
        cx,
        layers,
        &brush.brush.cast()?,
        (
            x + (side - brush.width) / 2.0,
            middle - brush.height / 2.0,
            brush.width,
            brush.height,
        ),
    )?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_empty_query_lists_nothing() {
        assert!(results("  ", ["Safari"]).is_empty());
    }

    #[test]
    fn sums_get_an_answer_and_plain_numbers_do_not() {
        assert_eq!(answer("2+3*4").as_deref(), Some("14"));
        assert_eq!(answer("42"), None);
        assert_eq!(answer("notepad"), None);
    }

    #[test]
    fn results_put_the_answer_first_and_files_last() {
        let rows = results("2+2", ["Calculator"]);
        assert_eq!(rows[1], Row::Answer("4".into()));
        assert_eq!(rows.last(), Some(&Row::Files));
    }

    #[test]
    fn settings_are_found_by_mac_names() {
        let rows = results("wallp", Vec::<&str>::new());
        let wallpaper = SETTINGS.iter().position(|(name, _)| *name == "Wallpaper");
        assert!(wallpaper.is_some_and(|index| rows.contains(&Row::Setting(index))));
    }

    #[test]
    fn setting_names_are_unique_and_open_settings() {
        let mut names: Vec<_> = SETTINGS.iter().map(|(name, _)| *name).collect();
        names.sort_unstable();
        names.dedup();
        assert_eq!(names.len(), SETTINGS.len());
        assert!(
            SETTINGS
                .iter()
                .all(|(_, uri)| uri.starts_with("ms-settings:"))
        );
    }

    #[test]
    fn file_search_escapes_the_query() {
        assert_eq!(files_uri(" tax 2026 "), "search-ms:query=tax%202026");
        assert_eq!(files_uri("a&b"), "search-ms:query=a%26b");
    }
}
