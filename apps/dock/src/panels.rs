//! The panels that hang from the menu bar in Muelle's macOS style: Control
//! Center, the battery, the Wi-Fi list and the calendar. Each reads what it
//! shows when it opens and keeps nothing once it closes; a slider moves its
//! fill without rebuilding the panel.

use std::time::{Duration, Instant};

use anyhow::Result;
use muelle_core::calendar;
use muelle_shell::{
    brightness::Brightness,
    launcher,
    power_mode::{self, PowerMode},
    status::AudioWatch,
    system, wifi,
};
use windows::{
    Devices::Radios::RadioKind,
    UI::Composition::{CompositionRoundedRectangleGeometry, VisualCollection},
    Win32::{
        Foundation::POINT,
        System::SystemInformation::GetLocalTime,
        UI::Input::KeyboardAndMouse::{VK_LEFT, VK_RIGHT},
    },
    core::Interface,
};
use windows_numerics::{Vector2, Vector3};

use crate::{
    gfx::{Ink, Symbol},
    radios,
    sheet::{self, Context, Hit, Reply, Sheet},
    surfaces::Surface,
    tokens::{self, rgba},
};

const WIFI: char = '\u{E701}';
const BLUETOOTH: char = '\u{E702}';
const MOON: char = '\u{E708}';
const SUN: char = '\u{E706}';
const LOCK: char = '\u{E72E}';
const CHECK: char = '\u{E73E}';
const PREVIOUS: char = '\u{E76B}';
const NEXT: char = '\u{E76C}';

/* ------------------------------------------------------------- Kit */

/// Text at `(x, y)` in the panel's ink; returns its width and height.
#[allow(clippy::too_many_arguments)]
pub(crate) fn text(
    cx: &Context,
    layers: &VisualCollection,
    value: &str,
    size: f32,
    bold: bool,
    x: f32,
    y: f32,
    opacity: f32,
) -> Result<(f32, f32)> {
    let brush = cx.text(value, size, bold)?;
    let sprite = sheet::place(
        cx,
        layers,
        &brush.brush.cast()?,
        (x, y, brush.width, brush.height),
    )?;
    if opacity < 1.0 {
        sprite.SetOpacity(opacity)?;
    }
    Ok((brush.width, brush.height))
}

/// Text vertically centred on `middle`.
#[allow(clippy::too_many_arguments)]
pub(crate) fn text_mid(
    cx: &Context,
    layers: &VisualCollection,
    value: &str,
    size: f32,
    bold: bool,
    x: f32,
    middle: f32,
    opacity: f32,
) -> Result<f32> {
    let brush = cx.text(value, size, bold)?;
    let sprite = sheet::place(
        cx,
        layers,
        &brush.brush.cast()?,
        (x, middle - brush.height / 2.0, brush.width, brush.height),
    )?;
    if opacity < 1.0 {
        sprite.SetOpacity(opacity)?;
    }
    Ok(brush.width)
}

/// A system font glyph centred in a box.
fn glyph(
    cx: &Context,
    layers: &VisualCollection,
    symbol: char,
    size: f32,
    ink: Ink,
    rect: (f32, f32, f32, f32),
) -> Result<()> {
    let brush = cx
        .gfx
        .glyph_brush(&[(symbol, 1.0)], cx.scale * size / 15.0, ink)?;
    let (x, y, width, height) = rect;
    sheet::place(
        cx,
        layers,
        &brush.brush.cast()?,
        (
            x + (width - brush.width) / 2.0,
            y + (height - brush.height) / 2.0,
            brush.width,
            brush.height,
        ),
    )?;
    Ok(())
}

/// A round button: the accent color when on, a quiet gray when off.
fn round_button(
    cx: &Context,
    layers: &VisualCollection,
    symbol: char,
    on: bool,
    x: f32,
    y: f32,
) -> Result<Hit> {
    let side = cx.px(28.0);
    let color = if on {
        tokens::accent()
    } else if cx.look.light {
        rgba(0, 0, 0, 26)
    } else {
        rgba(255, 255, 255, 36)
    };
    sheet::rounded(cx, layers, (x, y, side, side), side / 2.0, color)?;
    let ink = if on { Ink::Light } else { cx.ink() };
    glyph(cx, layers, symbol, 13.0, ink, (x, y, side, side))?;
    Ok(Hit::new(x, y, side, side))
}

/// A tile behind a group of controls.
pub(crate) fn tile(
    cx: &Context,
    layers: &VisualCollection,
    rect: (f32, f32, f32, f32),
) -> Result<()> {
    sheet::rounded(
        cx,
        layers,
        rect,
        cx.px(tokens::size::TILE_RADIUS),
        tokens::tile(cx.look.light),
    )
}

/// A row that opens something: hover-free, as macOS draws "… Settings…".
pub(crate) fn link(
    cx: &Context,
    layers: &VisualCollection,
    label: &str,
    x: f32,
    y: f32,
    width: f32,
) -> Result<Hit> {
    let height = cx.px(24.0);
    text_mid(
        cx,
        layers,
        label,
        tokens::font::BODY,
        false,
        x + cx.px(4.0),
        y + height / 2.0,
        1.0,
    )?;
    Ok(Hit::new(x, y, width, height))
}

pub(crate) fn separator(
    cx: &Context,
    layers: &VisualCollection,
    x: f32,
    y: f32,
    width: f32,
) -> Result<()> {
    sheet::rounded(
        cx,
        layers,
        (x, y, width, cx.px(1.0).max(1.0)),
        0.0,
        tokens::separator(cx.look.light),
    )
}

/// A macOS Control Center slider: a rounded track, a white fill from the
/// left with the symbol inside, and the fill's geometry kept so a drag
/// resizes it without rebuilding anything.
struct Slider {
    hit: Hit,
    fill: CompositionRoundedRectangleGeometry,
}

impl Slider {
    fn build(
        cx: &Context,
        layers: &VisualCollection,
        rect: (f32, f32, f32, f32),
        value: f32,
        symbol: char,
    ) -> Result<Self> {
        let (x, y, width, height) = rect;
        let c = &cx.gfx.compositor;
        sheet::rounded(
            cx,
            layers,
            rect,
            height / 2.0,
            if cx.look.light {
                rgba(0, 0, 0, 22)
            } else {
                rgba(255, 255, 255, 34)
            },
        )?;
        let fill = c.CreateRoundedRectangleGeometry()?;
        fill.SetCornerRadius(Vector2::new(height / 2.0, height / 2.0))?;
        let shape = c.CreateSpriteShapeWithGeometry(&fill)?;
        shape.SetFillBrush(&c.CreateColorBrushWithColor(rgba(255, 255, 255, 235))?)?;
        let visual = c.CreateShapeVisual()?;
        visual.SetSize(Vector2::new(width, height))?;
        visual.SetOffset(Vector3::new(x, y, 0.0))?;
        visual.Shapes()?.Append(&shape)?;
        layers.InsertAtTop(&visual)?;
        glyph(cx, layers, symbol, 12.0, Ink::Dark, (x, y, height, height))?;
        let slider = Self {
            hit: Hit::new(x, y, width, height),
            fill,
        };
        slider.show(value)?;
        Ok(slider)
    }

    /// Fills to `value` (0-1); the fill is never narrower than its knob.
    fn show(&self, value: f32) -> Result<()> {
        let width = self.hit.height + (self.hit.width - self.hit.height) * value.clamp(0.0, 1.0);
        self.fill.SetSize(Vector2::new(width, self.hit.height))?;
        Ok(())
    }
}

fn set_next(surface: Surface) -> Reply {
    crate::surfaces::chain(surface);
    Reply::Close
}

/* --------------------------------------------------- Control Center */

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum CcAction {
    Wifi,
    WifiList,
    Bluetooth,
    Focus,
    Display,
    Sound,
    Mute,
    Battery,
}

pub struct ControlCenter {
    anchor: POINT,
    wifi: Option<bool>,
    network: Option<String>,
    bluetooth: Option<bool>,
    brightness: Option<(Brightness, u8)>,
    audio: Option<AudioWatch>,
    volume: Option<(u8, bool)>,
    hits: Vec<(Hit, CcAction)>,
    /// Lock, screenshot and settings, left to right.
    quick: Vec<Hit>,
    display_slider: Option<Slider>,
    sound_slider: Option<Slider>,
    dragging: Option<CcAction>,
    brightness_sent: Instant,
}

impl ControlCenter {
    #[must_use]
    pub fn new(anchor: POINT) -> Self {
        let mut audio = AudioWatch::new(0, 0);
        let volume = audio
            .as_mut()
            .and_then(AudioWatch::volume)
            .map(|volume| (volume.percent, volume.muted));
        let networks = wifi::networks();
        Self {
            anchor,
            wifi: radios::is_on(RadioKind::WiFi),
            network: networks
                .into_iter()
                .find(|network| network.connected)
                .map(|network| network.ssid),
            bluetooth: radios::is_on(RadioKind::Bluetooth),
            brightness: Brightness::connect().and_then(|brightness| {
                let value = brightness.get()?;
                Some((brightness, value))
            }),
            audio,
            volume,
            hits: Vec::new(),
            quick: Vec::new(),
            display_slider: None,
            sound_slider: None,
            dragging: None,
            brightness_sent: Instant::now() - Duration::from_secs(1),
        }
    }

    fn slide(&mut self, action: CcAction, x: f32, final_value: bool) {
        match action {
            CcAction::Display => {
                if let (Some((brightness, value)), Some(slider)) =
                    (self.brightness.as_mut(), self.display_slider.as_ref())
                {
                    let fraction = slider.hit.fraction(x);
                    *value = (fraction * 100.0).round() as u8;
                    let _ = slider.show(fraction);
                    // WMI is slow: at most every 80 ms while dragging.
                    if final_value || self.brightness_sent.elapsed() > Duration::from_millis(80) {
                        brightness.set(*value);
                        self.brightness_sent = Instant::now();
                    }
                }
            }
            CcAction::Sound => {
                if let (Some(audio), Some(slider)) =
                    (self.audio.as_mut(), self.sound_slider.as_ref())
                {
                    let fraction = slider.hit.fraction(x);
                    let percent = (fraction * 100.0).round() as u8;
                    let _ = slider.show(fraction);
                    let _ = audio.set_percent(percent);
                    if let Some((value, _)) = self.volume.as_mut() {
                        *value = percent;
                    }
                }
            }
            _ => {}
        }
    }
}

impl Sheet for ControlCenter {
    fn size(&mut self, cx: &Context) -> (f32, f32) {
        let mut height = 12.0 + 132.0 + 10.0 + 52.0;
        if self.brightness.is_some() {
            height += 10.0 + 62.0;
        }
        if self.volume.is_some() {
            height += 10.0 + 62.0;
        }
        if system::battery().is_some() {
            height += 10.0 + 44.0;
        }
        height += 12.0;
        (cx.px(320.0), cx.px(height))
    }

    fn build(&mut self, cx: &Context, layers: &VisualCollection) -> Result<()> {
        self.hits.clear();
        self.quick.clear();
        let pad = cx.px(12.0);
        let gap = cx.px(10.0);
        let width = cx.px(320.0) - 2.0 * pad;
        let half = (width - gap) / 2.0;
        let mut y = pad;

        // Connectivity: Wi-Fi and Bluetooth on the left, Focus on the right.
        tile(cx, layers, (pad, y, half, cx.px(132.0)))?;
        let rows = [
            (
                WIFI,
                "Wi-Fi",
                self.wifi,
                match (self.wifi, &self.network) {
                    (Some(false), _) => "Off".to_owned(),
                    (_, Some(name)) => name.clone(),
                    _ => "Not Connected".to_owned(),
                },
                CcAction::Wifi,
            ),
            (
                BLUETOOTH,
                "Bluetooth",
                self.bluetooth,
                match self.bluetooth {
                    Some(true) => "On".to_owned(),
                    Some(false) => "Off".to_owned(),
                    None => "Unavailable".to_owned(),
                },
                CcAction::Bluetooth,
            ),
        ];
        for (index, (symbol, title, on, subtitle, action)) in rows.into_iter().enumerate() {
            let row_y = y + cx.px(12.0) + index as f32 * cx.px(58.0);
            let button = round_button(
                cx,
                layers,
                symbol,
                on == Some(true),
                pad + cx.px(10.0),
                row_y,
            )?;
            self.hits.push((button, action));
            let text_x = pad + cx.px(46.0);
            text(cx, layers, title, 12.5, true, text_x, row_y, 1.0)?;
            let short: String = subtitle.chars().take(16).collect();
            text(
                cx,
                layers,
                &short,
                11.0,
                false,
                text_x,
                row_y + cx.px(16.0),
                0.6,
            )?;
            if action == CcAction::Wifi {
                self.hits.push((
                    Hit::new(text_x, row_y, half - cx.px(46.0), cx.px(32.0)),
                    CcAction::WifiList,
                ));
            }
        }
        let right = pad + half + gap;
        tile(cx, layers, (right, y, half, cx.px(132.0)))?;
        let focus = round_button(
            cx,
            layers,
            MOON,
            false,
            right + cx.px(10.0),
            y + cx.px(12.0),
        )?;
        self.hits.push((focus, CcAction::Focus));
        text(
            cx,
            layers,
            "Focus",
            12.5,
            true,
            right + cx.px(46.0),
            y + cx.px(18.0),
            1.0,
        )?;
        text(
            cx,
            layers,
            "Notifications",
            11.0,
            false,
            right + cx.px(10.0),
            y + cx.px(70.0),
            0.6,
        )?;
        self.hits
            .push((Hit::new(right, y, half, cx.px(132.0)), CcAction::Focus));
        y += cx.px(132.0) + gap;

        // A row of quick buttons: lock, screenshot, settings.
        tile(cx, layers, (pad, y, width, cx.px(52.0)))?;
        let quick = [
            (LOCK, "Lock"),
            ('\u{E722}', "Screenshot"),
            ('\u{E713}', "Settings"),
        ];
        let slot = width / quick.len() as f32;
        for (index, (symbol, label)) in quick.into_iter().enumerate() {
            let x = pad + slot * index as f32;
            glyph(
                cx,
                layers,
                symbol,
                14.0,
                cx.ink(),
                (x, y + cx.px(6.0), slot, cx.px(22.0)),
            )?;
            let brush = cx.text(label, 10.5, false)?;
            sheet::place(
                cx,
                layers,
                &brush.brush.cast()?,
                (
                    x + (slot - brush.width) / 2.0,
                    y + cx.px(30.0),
                    brush.width,
                    brush.height,
                ),
            )?
            .SetOpacity(0.7)?;
            self.quick.push(Hit::new(x, y, slot, cx.px(52.0)));
        }
        y += cx.px(52.0) + gap;

        // Display and Sound sliders.
        self.display_slider = None;
        if let Some((_, value)) = &self.brightness {
            tile(cx, layers, (pad, y, width, cx.px(62.0)))?;
            text(
                cx,
                layers,
                "Display",
                12.5,
                true,
                pad + cx.px(10.0),
                y + cx.px(8.0),
                1.0,
            )?;
            let slider = Slider::build(
                cx,
                layers,
                (
                    pad + cx.px(10.0),
                    y + cx.px(30.0),
                    width - cx.px(20.0),
                    cx.px(22.0),
                ),
                f32::from(*value) / 100.0,
                SUN,
            )?;
            self.hits.push((slider.hit, CcAction::Display));
            self.display_slider = Some(slider);
            y += cx.px(62.0) + gap;
        }
        self.sound_slider = None;
        if let Some((percent, muted)) = self.volume {
            tile(cx, layers, (pad, y, width, cx.px(62.0)))?;
            text(
                cx,
                layers,
                "Sound",
                12.5,
                true,
                pad + cx.px(10.0),
                y + cx.px(8.0),
                1.0,
            )?;
            let speaker = cx.gfx.symbol_brush(
                Symbol::Speaker { level: 3, muted },
                cx.scale * 0.8,
                cx.ink(),
            )?;
            let speaker_x = pad + width - cx.px(10.0) - speaker.width;
            sheet::label(cx, layers, &speaker, speaker_x, y + cx.px(8.0))?;
            self.hits.push((
                Hit::new(
                    speaker_x - cx.px(4.0),
                    y + cx.px(4.0),
                    speaker.width + cx.px(8.0),
                    cx.px(22.0),
                ),
                CcAction::Mute,
            ));
            let slider = Slider::build(
                cx,
                layers,
                (
                    pad + cx.px(10.0),
                    y + cx.px(30.0),
                    width - cx.px(20.0),
                    cx.px(22.0),
                ),
                if muted {
                    0.0
                } else {
                    f32::from(percent) / 100.0
                },
                '\u{E767}',
            )?;
            self.hits.push((slider.hit, CcAction::Sound));
            self.sound_slider = Some(slider);
            y += cx.px(62.0) + gap;
        }
        if let Some(battery) = system::battery() {
            tile(cx, layers, (pad, y, width, cx.px(44.0)))?;
            let icon = cx.gfx.battery_brush(
                battery.percent,
                battery.charging,
                battery.saver,
                cx.scale,
                cx.ink(),
            )?;
            sheet::label(
                cx,
                layers,
                &icon,
                pad + cx.px(12.0),
                y + (cx.px(44.0) - icon.height) / 2.0,
            )?;
            text_mid(
                cx,
                layers,
                &format!("Battery  {}%", battery.percent),
                12.5,
                true,
                pad + cx.px(48.0),
                y + cx.px(22.0),
                1.0,
            )?;
            self.hits
                .push((Hit::new(pad, y, width, cx.px(44.0)), CcAction::Battery));
        }
        Ok(())
    }

    fn pointer_down(&mut self, cx: &Context, x: f32, y: f32) -> Reply {
        if let Some((_, action)) = self.hits.iter().find(|(hit, action)| {
            hit.contains(x, y) && matches!(action, CcAction::Display | CcAction::Sound)
        }) {
            self.dragging = Some(*action);
            self.slide(*action, x, false);
        }
        let _ = cx;
        Reply::Nothing
    }

    fn pointer_move(&mut self, _cx: &Context, x: f32, _y: f32, pressed: bool) -> Reply {
        if pressed && let Some(action) = self.dragging {
            self.slide(action, x, false);
        }
        Reply::Nothing
    }

    fn pointer_up(&mut self, _cx: &Context, x: f32, y: f32) -> Reply {
        if let Some(action) = self.dragging.take() {
            self.slide(action, x, true);
            return Reply::Nothing;
        }
        if let Some(index) = self.quick.iter().position(|hit| hit.contains(x, y)) {
            match index {
                0 => {
                    // SAFETY: The documented way to lock the session.
                    let _ = unsafe { windows::Win32::System::Shutdown::LockWorkStation() };
                }
                1 => {
                    let _ = launcher::open("ms-screenclip:");
                }
                _ => {
                    let _ = launcher::open("ms-settings:");
                }
            }
            return Reply::Close;
        }
        let Some((_, action)) = self
            .hits
            .iter()
            .find(|(hit, _)| hit.contains(x, y))
            .copied()
        else {
            return Reply::Nothing;
        };
        match action {
            CcAction::Wifi => {
                let on = self.wifi != Some(true);
                if radios::set(RadioKind::WiFi, on) {
                    self.wifi = Some(on);
                }
                Reply::Redraw
            }
            CcAction::WifiList => set_next(Surface::Network(self.anchor)),
            CcAction::Bluetooth => {
                let on = self.bluetooth != Some(true);
                if radios::set(RadioKind::Bluetooth, on) {
                    self.bluetooth = Some(on);
                }
                Reply::Redraw
            }
            CcAction::Focus => {
                // Windows has no public switch for Do Not Disturb: its page.
                let _ = launcher::open("ms-settings:notifications");
                Reply::Close
            }
            CcAction::Mute => {
                if let Some(audio) = self.audio.as_mut() {
                    let _ = audio.toggle_mute();
                    self.volume = audio.volume().map(|volume| (volume.percent, volume.muted));
                }
                Reply::Redraw
            }
            CcAction::Battery => set_next(Surface::Battery(self.anchor)),
            CcAction::Display | CcAction::Sound => Reply::Nothing,
        }
    }
}

/* ------------------------------------------------------------ Battery */

pub struct BatteryPanel {
    mode: Option<PowerMode>,
    hits: Vec<(Hit, Option<PowerMode>)>,
}

impl BatteryPanel {
    #[must_use]
    pub fn new() -> Self {
        Self {
            mode: power_mode::get(),
            hits: Vec::new(),
        }
    }
}

/// "3:25 remaining" from seconds.
#[must_use]
pub fn remaining(seconds: u32) -> String {
    let minutes = seconds / 60;
    format!("{}:{:02} remaining", minutes / 60, minutes % 60)
}

impl Sheet for BatteryPanel {
    fn size(&mut self, cx: &Context) -> (f32, f32) {
        let mode = if self.mode.is_some() { 96.0 } else { 0.0 };
        (cx.px(290.0), cx.px(120.0 + mode))
    }

    fn build(&mut self, cx: &Context, layers: &VisualCollection) -> Result<()> {
        self.hits.clear();
        let pad = cx.px(14.0);
        let width = cx.px(290.0) - 2.0 * pad;
        let battery = system::battery();
        let mut y = pad;
        text(cx, layers, "Battery", 13.5, true, pad, y, 1.0)?;
        if let Some(battery) = battery {
            let percent = cx.text(&format!("{}%", battery.percent), 13.5, false)?;
            sheet::label(cx, layers, &percent, pad + width - percent.width, y)?;
            y += cx.px(26.0);
            let source = if battery.charging {
                "Power Source: Power Adapter"
            } else {
                "Power Source: Battery"
            };
            text(cx, layers, source, 12.0, false, pad, y, 0.7)?;
            y += cx.px(20.0);
            let estimate = if battery.charging {
                "Charging".to_owned()
            } else {
                system::battery_seconds_left().map_or_else(|| "Calculating…".to_owned(), remaining)
            };
            text(cx, layers, &estimate, 12.0, false, pad, y, 0.7)?;
        } else {
            y += cx.px(26.0);
            text(cx, layers, "No battery", 12.0, false, pad, y, 0.7)?;
            y += cx.px(20.0);
        }
        y += cx.px(26.0);
        if let Some(current) = self.mode {
            separator(cx, layers, pad, y, width)?;
            y += cx.px(10.0);
            text(cx, layers, "Power Mode", 12.0, true, pad, y, 0.7)?;
            y += cx.px(22.0);
            for mode in PowerMode::ALL {
                let row = Hit::new(pad - cx.px(4.0), y, width + cx.px(8.0), cx.px(22.0));
                if mode == current {
                    glyph(
                        cx,
                        layers,
                        CHECK,
                        11.0,
                        cx.ink(),
                        (pad, y, cx.px(14.0), cx.px(22.0)),
                    )?;
                }
                text_mid(
                    cx,
                    layers,
                    mode.label(),
                    tokens::font::BODY,
                    false,
                    pad + cx.px(20.0),
                    y + cx.px(11.0),
                    1.0,
                )?;
                self.hits.push((row, Some(mode)));
                y += cx.px(22.0);
            }
            y += cx.px(4.0);
        }
        separator(cx, layers, pad, y, width)?;
        let settings = link(
            cx,
            layers,
            "Battery Settings…",
            pad - cx.px(4.0),
            y + cx.px(6.0),
            width,
        )?;
        self.hits.push((settings, None));
        Ok(())
    }

    fn pointer_up(&mut self, _cx: &Context, x: f32, y: f32) -> Reply {
        match self.hits.iter().find(|(hit, _)| hit.contains(x, y)) {
            Some((_, Some(mode))) => {
                if power_mode::set(*mode) {
                    self.mode = Some(*mode);
                }
                Reply::Redraw
            }
            Some((_, None)) => {
                launcher::open_power_settings();
                Reply::Close
            }
            None => Reply::Nothing,
        }
    }
}

impl Default for BatteryPanel {
    fn default() -> Self {
        Self::new()
    }
}

/* --------------------------------------------------------------- Wi-Fi */

pub struct NetworkPanel {
    on: Option<bool>,
    networks: Vec<wifi::Network>,
    hits: Vec<(Hit, NetworkAction)>,
}

#[derive(Clone, Debug)]
enum NetworkAction {
    Toggle,
    Join(Option<String>),
    Settings,
}

/// At most this many networks are listed, as macOS does before "Other".
const NETWORK_ROWS: usize = 9;

impl NetworkPanel {
    #[must_use]
    pub fn new() -> Self {
        wifi::scan();
        Self {
            on: radios::is_on(RadioKind::WiFi),
            networks: wifi::networks(),
            hits: Vec::new(),
        }
    }
}

impl Sheet for NetworkPanel {
    fn size(&mut self, cx: &Context) -> (f32, f32) {
        let rows = if self.on == Some(false) {
            0
        } else {
            self.networks.len().min(NETWORK_ROWS)
        };
        (cx.px(300.0), cx.px(52.0 + 26.0 * rows as f32 + 46.0))
    }

    fn build(&mut self, cx: &Context, layers: &VisualCollection) -> Result<()> {
        self.hits.clear();
        let pad = cx.px(14.0);
        let width = cx.px(300.0) - 2.0 * pad;
        let mut y = pad;
        text(cx, layers, "Wi-Fi", 13.5, true, pad, y + cx.px(3.0), 1.0)?;
        // The switch at the right.
        let (switch_w, switch_h) = (cx.px(32.0), cx.px(18.0));
        let switch_x = pad + width - switch_w;
        let on = self.on != Some(false);
        sheet::rounded(
            cx,
            layers,
            (switch_x, y + cx.px(2.0), switch_w, switch_h),
            switch_h / 2.0,
            if on {
                tokens::accent()
            } else {
                rgba(128, 128, 128, 120)
            },
        )?;
        let knob = switch_h - cx.px(4.0);
        let knob_x = if on {
            switch_x + switch_w - knob - cx.px(2.0)
        } else {
            switch_x + cx.px(2.0)
        };
        sheet::rounded(
            cx,
            layers,
            (knob_x, y + cx.px(4.0), knob, knob),
            knob / 2.0,
            rgba(255, 255, 255, 255),
        )?;
        self.hits.push((
            Hit::new(switch_x, y, switch_w, cx.px(22.0)),
            NetworkAction::Toggle,
        ));
        y += cx.px(30.0);
        separator(cx, layers, pad, y, width)?;
        y += cx.px(8.0);
        if on {
            for network in self.networks.iter().take(NETWORK_ROWS) {
                let row_h = cx.px(26.0);
                let middle = y + row_h / 2.0;
                let bars = match network.signal {
                    0..=33 => 1,
                    34..=66 => 2,
                    _ => 3,
                };
                let signal = cx.gfx.symbol_brush(
                    Symbol::Wifi {
                        bars,
                        connected: true,
                    },
                    cx.scale * 0.85,
                    cx.ink(),
                )?;
                let icon_side = cx.px(22.0);
                sheet::rounded(
                    cx,
                    layers,
                    (pad, middle - icon_side / 2.0, icon_side, icon_side),
                    icon_side / 2.0,
                    if network.connected {
                        tokens::accent()
                    } else {
                        tokens::tile(cx.look.light)
                    },
                )?;
                sheet::label(
                    cx,
                    layers,
                    &signal,
                    pad + (icon_side - signal.width) / 2.0,
                    middle - signal.height / 2.0,
                )?;
                let name: String = network.ssid.chars().take(28).collect();
                text_mid(
                    cx,
                    layers,
                    &name,
                    tokens::font::BODY,
                    network.connected,
                    pad + icon_side + cx.px(10.0),
                    middle,
                    1.0,
                )?;
                if network.secured {
                    glyph(
                        cx,
                        layers,
                        LOCK,
                        10.0,
                        cx.ink(),
                        (pad + width - cx.px(16.0), y, cx.px(16.0), row_h),
                    )?;
                }
                self.hits.push((
                    Hit::new(pad - cx.px(4.0), y, width + cx.px(8.0), row_h),
                    NetworkAction::Join(if network.connected {
                        None
                    } else {
                        network.profile.clone().or_else(|| Some(String::new()))
                    }),
                ));
                y += row_h;
            }
        }
        y += cx.px(6.0);
        separator(cx, layers, pad, y, width)?;
        let settings = link(
            cx,
            layers,
            "Wi-Fi Settings…",
            pad - cx.px(4.0),
            y + cx.px(8.0),
            width,
        )?;
        self.hits.push((settings, NetworkAction::Settings));
        Ok(())
    }

    fn pointer_up(&mut self, _cx: &Context, x: f32, y: f32) -> Reply {
        let Some((_, action)) = self
            .hits
            .iter()
            .find(|(hit, _)| hit.contains(x, y))
            .cloned()
        else {
            return Reply::Nothing;
        };
        match action {
            NetworkAction::Toggle => {
                let on = self.on == Some(false);
                if radios::set(RadioKind::WiFi, on) {
                    self.on = Some(on);
                    if on {
                        wifi::scan();
                    }
                    self.networks = wifi::networks();
                }
                // The panel's height follows the list.
                Reply::Redraw
            }
            NetworkAction::Join(None) => Reply::Nothing,
            NetworkAction::Join(Some(profile)) if !profile.is_empty() => {
                wifi::connect(&profile);
                Reply::Close
            }
            NetworkAction::Join(Some(_)) => {
                // A new network needs its password: Windows' own list asks.
                launcher::open_network_list();
                Reply::Close
            }
            NetworkAction::Settings => {
                let _ = launcher::open("ms-settings:network-wifi");
                Reply::Close
            }
        }
    }
}

impl Default for NetworkPanel {
    fn default() -> Self {
        Self::new()
    }
}

/* ------------------------------------------------------------ Calendar */

pub struct CalendarPanel {
    year: i32,
    month: u32,
    today: (i32, u32, u32),
    hits: Vec<(Hit, i32)>,
}

const MONTHS: [&str; 12] = [
    "January",
    "February",
    "March",
    "April",
    "May",
    "June",
    "July",
    "August",
    "September",
    "October",
    "November",
    "December",
];

impl CalendarPanel {
    #[must_use]
    pub fn new() -> Self {
        // SAFETY: Reads the local clock.
        let now = unsafe { GetLocalTime() };
        let today = (
            i32::from(now.wYear),
            u32::from(now.wMonth),
            u32::from(now.wDay),
        );
        Self {
            year: today.0,
            month: today.1,
            today,
            hits: Vec::new(),
        }
    }

    fn step(&mut self, by: i32) -> Reply {
        (self.year, self.month) = calendar::step(self.year, self.month, by);
        Reply::Redraw
    }
}

impl Default for CalendarPanel {
    fn default() -> Self {
        Self::new()
    }
}

/// Hits with this value open Windows' notification center; 0 goes back to
/// this month, 2 opens the date settings.
const OPEN_NOTIFICATIONS: i32 = 99;
const TODAY: i32 = 0;
const DATE_SETTINGS: i32 = 2;

impl Sheet for CalendarPanel {
    fn size(&mut self, cx: &Context) -> (f32, f32) {
        (cx.px(268.0), cx.px(318.0))
    }

    fn build(&mut self, cx: &Context, layers: &VisualCollection) -> Result<()> {
        self.hits.clear();
        let pad = cx.px(14.0);
        let width = cx.px(268.0) - 2.0 * pad;
        let mut y = pad;
        let title = format!("{} {}", MONTHS[(self.month - 1) as usize], self.year);
        let (_, title_h) = text(cx, layers, &title, 14.0, true, pad, y, 1.0)?;
        let arrow = cx.px(22.0);
        for (index, (symbol, by)) in [(PREVIOUS, -1), (NEXT, 1)].into_iter().enumerate() {
            let x = pad + width - 2.0 * arrow + index as f32 * arrow;
            glyph(cx, layers, symbol, 11.0, cx.ink(), (x, y, arrow, title_h))?;
            self.hits.push((Hit::new(x, y, arrow, title_h), by));
        }
        self.hits
            .push((Hit::new(pad, y, width - 2.0 * arrow, title_h), TODAY));
        y += title_h + cx.px(10.0);

        let cell = width / 7.0;
        for (index, day) in ["S", "M", "T", "W", "T", "F", "S"].into_iter().enumerate() {
            let brush = cx.text(day, 11.0, true)?;
            sheet::place(
                cx,
                layers,
                &brush.brush.cast()?,
                (
                    pad + index as f32 * cell + (cell - brush.width) / 2.0,
                    y,
                    brush.width,
                    brush.height,
                ),
            )?
            .SetOpacity(0.55)?;
        }
        y += cx.px(20.0);
        let row_h = cx.px(30.0);
        for (row, week) in calendar::grid(self.year, self.month, 0).iter().enumerate() {
            for (column, day) in week.iter().enumerate() {
                let Some(day) = day else { continue };
                let x = pad + column as f32 * cell;
                let top = y + row as f32 * row_h;
                let is_today = (self.year, self.month, *day) == self.today;
                if is_today {
                    let side = cx.px(26.0);
                    sheet::rounded(
                        cx,
                        layers,
                        (
                            x + (cell - side) / 2.0,
                            top + (row_h - side) / 2.0,
                            side,
                            side,
                        ),
                        side / 2.0,
                        tokens::accent(),
                    )?;
                }
                let brush = if is_today {
                    cx.text_ink(&day.to_string(), 12.5, true, Ink::Light)?
                } else {
                    cx.text(&day.to_string(), 12.5, false)?
                };
                sheet::place(
                    cx,
                    layers,
                    &brush.brush.cast()?,
                    (
                        x + (cell - brush.width) / 2.0,
                        top + (row_h - brush.height) / 2.0,
                        brush.width,
                        brush.height,
                    ),
                )?;
            }
        }
        y += 6.0 * row_h + cx.px(4.0);
        separator(cx, layers, pad, y, width)?;
        let half = width / 2.0;
        let notifications = link(
            cx,
            layers,
            "Notifications",
            pad - cx.px(4.0),
            y + cx.px(6.0),
            half,
        )?;
        self.hits.push((notifications, OPEN_NOTIFICATIONS));
        let settings = link(cx, layers, "Date & Time…", pad + half, y + cx.px(6.0), half)?;
        self.hits.push((settings, DATE_SETTINGS));
        Ok(())
    }

    fn pointer_up(&mut self, _cx: &Context, x: f32, y: f32) -> Reply {
        match self
            .hits
            .iter()
            .find(|(hit, _)| hit.contains(x, y))
            .map(|(_, value)| *value)
        {
            Some(OPEN_NOTIFICATIONS) => {
                launcher::open_notifications();
                Reply::Close
            }
            Some(DATE_SETTINGS) => {
                let _ = launcher::open("ms-settings:dateandtime");
                Reply::Close
            }
            Some(TODAY) => {
                (self.year, self.month) = (self.today.0, self.today.1);
                Reply::Redraw
            }
            Some(by) => self.step(by),
            None => Reply::Nothing,
        }
    }

    fn key(&mut self, _cx: &Context, key: u16) -> Reply {
        match key {
            k if k == VK_LEFT.0 => self.step(-1),
            k if k == VK_RIGHT.0 => self.step(1),
            k if k == windows::Win32::UI::Input::KeyboardAndMouse::VK_ESCAPE.0 => Reply::Close,
            _ => Reply::Nothing,
        }
    }

    fn wheel(&mut self, _cx: &Context, delta: i16) -> Reply {
        self.step(if delta < 0 { 1 } else { -1 })
    }
}

#[cfg(test)]
mod tests {
    use super::remaining;

    #[test]
    fn remaining_time_reads_like_macos() {
        assert_eq!(remaining(3 * 3600 + 25 * 60 + 10), "3:25 remaining");
        assert_eq!(remaining(59), "0:00 remaining");
    }
}
