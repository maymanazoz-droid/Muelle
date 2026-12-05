//! The system monitor's panel, under the readings in the menu bar: a graph
//! of the last minute of each share, the network's speed and the programs
//! that use the processor most. It samples every two seconds only while it
//! is open, and reads the process list only then.

use std::time::Instant;

use anyhow::Result;
use muelle_core::processes::{self, Process, Use};
use muelle_shell::{
    launcher,
    monitor::{Extras, Reading, Sampler, format_rate},
};
use windows::UI::Composition::VisualCollection;

use crate::{
    menubar::monitor::{self as history, HISTORY, Series},
    panels::{link, separator, text, text_mid},
    sheet::{self, Context, Hit, Reply, Sheet},
    tokens,
};

const WIDTH: f32 = 320.0;
const GRAPH_HEIGHT: f32 = 30.0;
const SERIES_HEIGHT: f32 = 58.0;
const PROGRAM_ROWS: usize = 5;
const EVERY_MS: u32 = 2_000;

pub struct MonitorPanel {
    sampler: Sampler,
    reading: Reading,
    series: Vec<(Series, Vec<u8>)>,
    processes: Vec<Process>,
    processes_at: Instant,
    cores: u32,
    top: Vec<Use>,
    hits: Vec<Hit>,
}

impl MonitorPanel {
    #[must_use]
    pub fn new() -> Self {
        let mut sampler = Sampler::with(Extras {
            gpu: true,
            disk: true,
        });
        let reading = sampler.sample();
        let series = Series::ALL
            .into_iter()
            .map(|series| (series, history::history(series)))
            .collect();
        Self {
            sampler,
            reading,
            series,
            processes: muelle_shell::processes::snapshot(),
            processes_at: Instant::now(),
            cores: muelle_shell::processes::cores(),
            top: Vec::new(),
            hits: Vec::new(),
        }
    }

    /// The shares with something to show: CPU and memory always, the GPU
    /// and disks once they have a value.
    fn shown(&self) -> Vec<&(Series, Vec<u8>)> {
        self.series
            .iter()
            .filter(|(series, values)| {
                matches!(series, Series::Cpu | Series::Memory)
                    || !values.is_empty()
                    || series.value(&self.reading).is_some()
            })
            .collect()
    }
}

impl Default for MonitorPanel {
    fn default() -> Self {
        Self::new()
    }
}

/// "350 MB", "1.2 GB".
#[must_use]
pub fn memory_text(bytes: u64) -> String {
    const MB: f64 = 1024.0 * 1024.0;
    let megabytes = bytes as f64 / MB;
    if megabytes < 1000.0 {
        format!("{} MB", megabytes.round())
    } else {
        format!("{:.1} GB", megabytes / 1024.0)
    }
}

impl Sheet for MonitorPanel {
    fn size(&mut self, cx: &Context) -> (f32, f32) {
        let series = self.shown().len() as f32 * SERIES_HEIGHT;
        let programs = PROGRAM_ROWS as f32 * 22.0;
        (
            cx.px(WIDTH),
            cx.px(14.0 + series + 26.0 + 12.0 + 22.0 + programs + 12.0 + 30.0),
        )
    }

    fn build(&mut self, cx: &Context, layers: &VisualCollection) -> Result<()> {
        self.hits.clear();
        let pad = cx.px(14.0);
        let width = cx.px(WIDTH) - 2.0 * pad;
        let mut y = pad;
        let reading = self.reading;
        let shown: Vec<(Series, Vec<u8>)> = self.shown().into_iter().cloned().collect();
        for (series, values) in &shown {
            let name = match series {
                Series::Cpu => "CPU",
                Series::Memory => "Memory",
                Series::Gpu => "GPU",
                Series::Disk => "Disk",
            };
            text(cx, layers, name, tokens::font::BODY, true, pad, y, 1.0)?;
            let mut value = series
                .value(&reading)
                .map_or_else(|| "—".to_owned(), |value| format!("{value}%"));
            if *series == Series::Disk
                && let (Some(read), Some(write)) = (reading.disk_read, reading.disk_write)
            {
                value = format!(
                    "{value}  R {}  W {}",
                    format_rate(read, false),
                    format_rate(write, false)
                );
            }
            let brush = cx.text(&value, tokens::font::SMALL, false)?;
            sheet::label(
                cx,
                layers,
                &brush,
                pad + width - brush.width,
                y + cx.px(2.0),
            )?;
            let graph_y = y + cx.px(20.0);
            sheet::rounded(
                cx,
                layers,
                (pad, graph_y, width, cx.px(GRAPH_HEIGHT)),
                cx.px(5.0),
                tokens::tile(cx.look.light),
            )?;
            if values.len() > 1 {
                let graph = cx.gfx.sparkline_brush(
                    values,
                    width - cx.px(4.0),
                    cx.px(GRAPH_HEIGHT) - cx.px(4.0),
                    cx.ink(),
                )?;
                sheet::label(cx, layers, &graph, pad + cx.px(2.0), graph_y + cx.px(2.0))?;
            }
            y += cx.px(SERIES_HEIGHT);
        }

        let speed = |value: Option<u64>| {
            value.map_or_else(|| "—".to_owned(), |value| format_rate(value, false))
        };
        text_mid(
            cx,
            layers,
            &format!(
                "Network   ↑ {}   ↓ {}",
                speed(reading.up),
                speed(reading.down)
            ),
            tokens::font::BODY,
            false,
            pad,
            y + cx.px(10.0),
            1.0,
        )?;
        y += cx.px(26.0);
        separator(cx, layers, pad, y, width)?;
        y += cx.px(12.0);
        text(
            cx,
            layers,
            "Top Processes",
            tokens::font::SMALL,
            true,
            pad,
            y,
            0.6,
        )?;
        y += cx.px(22.0);
        for program in self.top.iter().take(PROGRAM_ROWS) {
            let middle = y + cx.px(11.0);
            let name: String = program.name.chars().take(26).collect();
            text_mid(
                cx,
                layers,
                &name,
                tokens::font::BODY,
                false,
                pad,
                middle,
                1.0,
            )?;
            let figures = format!("{:.0}%   {}", program.cpu, memory_text(program.memory));
            let brush = cx.text(&figures, tokens::font::SMALL, false)?;
            sheet::label(
                cx,
                layers,
                &brush,
                pad + width - brush.width,
                middle - brush.height / 2.0,
            )?;
            y += cx.px(22.0);
        }
        if self.top.is_empty() {
            text_mid(
                cx,
                layers,
                "Measuring…",
                tokens::font::BODY,
                false,
                pad,
                y + cx.px(11.0),
                0.6,
            )?;
        }
        y = cx.px(14.0)
            + shown.len() as f32 * cx.px(SERIES_HEIGHT)
            + cx.px(26.0 + 12.0 + 22.0)
            + PROGRAM_ROWS as f32 * cx.px(22.0)
            + cx.px(6.0);
        separator(cx, layers, pad, y, width)?;
        let open = link(
            cx,
            layers,
            "Open Task Manager…",
            pad - cx.px(4.0),
            y + cx.px(4.0),
            width,
        )?;
        self.hits.push(open);
        Ok(())
    }

    fn pointer_up(&mut self, _cx: &Context, x: f32, y: f32) -> Reply {
        if self.hits.iter().any(|hit| hit.contains(x, y)) {
            let _ = launcher::open("taskmgr.exe");
            return Reply::Close;
        }
        Reply::Nothing
    }

    fn tick_ms(&self) -> Option<u32> {
        Some(EVERY_MS)
    }

    fn tick(&mut self, _cx: &Context) -> Reply {
        self.reading = self.sampler.sample();
        for (series, values) in &mut self.series {
            if let Some(value) = series.value(&self.reading) {
                if values.len() == HISTORY {
                    values.remove(0);
                }
                values.push(value);
            }
        }
        let now = muelle_shell::processes::snapshot();
        let elapsed = self.processes_at.elapsed().as_nanos() / 100;
        self.top = processes::top(
            &self.processes,
            &now,
            u64::try_from(elapsed).unwrap_or(u64::MAX),
            self.cores,
            PROGRAM_ROWS,
        );
        self.processes = now;
        self.processes_at = Instant::now();
        Reply::Redraw
    }
}

#[cfg(test)]
mod tests {
    use super::memory_text;

    #[test]
    fn memory_reads_in_megabytes_then_gigabytes() {
        assert_eq!(memory_text(350 * 1024 * 1024), "350 MB");
        assert_eq!(memory_text(1229 * 1024 * 1024), "1.2 GB");
        assert_eq!(memory_text(0), "0 MB");
    }
}
