//! What the system monitor shows in the bar: which readings, in which
//! columns, and the last minute of each share for its graphs. The history
//! is kept here too, so that the monitor's panel opens with it.

use std::{collections::VecDeque, sync::Mutex};

use muelle_config::{MonitorItems, MonitorStyle};
use muelle_shell::monitor::{Reading, format_rate};

/// Samples kept for a graph: a minute at one every two seconds.
pub const HISTORY: usize = 30;

/// A share the monitor follows over time.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Series {
    Cpu,
    Memory,
    Gpu,
    Disk,
}

impl Series {
    pub const ALL: [Self; 4] = [Self::Cpu, Self::Memory, Self::Gpu, Self::Disk];

    const fn index(self) -> usize {
        match self {
            Self::Cpu => 0,
            Self::Memory => 1,
            Self::Gpu => 2,
            Self::Disk => 3,
        }
    }

    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Cpu => "CPU",
            Self::Memory => "RAM",
            Self::Gpu => "GPU",
            Self::Disk => "SSD",
        }
    }

    #[must_use]
    pub const fn value(self, reading: &Reading) -> Option<u8> {
        match self {
            Self::Cpu => reading.cpu,
            Self::Memory => reading.memory,
            Self::Gpu => reading.gpu,
            Self::Disk => reading.disk,
        }
    }

    const fn shown(self, items: &MonitorItems) -> bool {
        match self {
            Self::Cpu => items.cpu,
            Self::Memory => items.memory,
            Self::Gpu => items.gpu,
            Self::Disk => items.disk,
        }
    }
}

static RECENT: Mutex<[VecDeque<u8>; 4]> = Mutex::new([const { VecDeque::new() }; 4]);

/// Adds a reading to the history; shares without a value are skipped.
pub fn record(reading: &Reading) {
    let mut recent = RECENT
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    for series in Series::ALL {
        if let Some(value) = series.value(reading) {
            let values = &mut recent[series.index()];
            if values.len() == HISTORY {
                values.pop_front();
            }
            values.push_back(value);
        }
    }
}

/// The last minute of `series`, oldest first.
#[must_use]
pub fn history(series: Series) -> Vec<u8> {
    RECENT
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)[series.index()]
    .iter()
    .copied()
    .collect()
}

/// Forgets the history: after a pause it would join two unrelated minutes.
pub fn clear() {
    for values in RECENT
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .iter_mut()
    {
        values.clear();
    }
}

/// One column of the monitor: one or two lines of text, a line over a
/// graph, or a value beside a small picture of its part.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Column {
    pub lines: Vec<String>,
    pub graph: Option<Vec<u8>>,
    pub icon: Option<Series>,
}

/// The columns for `reading`, left to right: shares two to a column (or
/// each over its graph), then upload over download.
#[must_use]
pub fn columns(
    reading: &Reading,
    items: &MonitorItems,
    style: MonitorStyle,
    comma: bool,
    history: impl Fn(Series) -> Vec<u8>,
) -> Vec<Column> {
    let value = |series: Series| {
        series
            .value(reading)
            .map_or_else(|| "—".to_owned(), |value| format!("{value}%"))
    };
    let share = |series: Series| {
        series.value(reading).map_or_else(
            || format!("{} —", series.label()),
            |value| format!("{} {value}%", series.label()),
        )
    };
    let shown: Vec<Series> = Series::ALL
        .into_iter()
        .filter(|series| series.shown(items))
        .collect();
    let mut columns: Vec<Column> = match style {
        MonitorStyle::Graph => shown
            .iter()
            .map(|series| Column {
                lines: vec![share(*series)],
                graph: Some(history(*series)),
                icon: None,
            })
            .collect(),
        MonitorStyle::Icons => shown
            .iter()
            .map(|series| Column {
                lines: vec![value(*series)],
                graph: None,
                icon: Some(*series),
            })
            .collect(),
        MonitorStyle::Text => shown
            .chunks(2)
            .map(|pair| Column {
                lines: pair.iter().map(|series| share(*series)).collect(),
                graph: None,
                icon: None,
            })
            .collect(),
    };
    if items.network {
        let speed = |arrow: char, value: Option<u64>| {
            value.map_or_else(
                || format!("{arrow} —"),
                |value| format!("{arrow} {}", format_rate(value, comma)),
            )
        };
        columns.push(Column {
            lines: vec![speed('↑', reading.up), speed('↓', reading.down)],
            graph: None,
            icon: None,
        });
    }
    columns
}

#[cfg(test)]
mod tests {
    use super::*;

    fn reading() -> Reading {
        Reading {
            cpu: Some(12),
            memory: Some(48),
            gpu: Some(3),
            disk: None,
            up: Some(12 * 1024),
            down: Some(0),
            ..Reading::default()
        }
    }

    fn no_history(_: Series) -> Vec<u8> {
        Vec::new()
    }

    #[test]
    fn the_default_items_keep_the_original_two_columns() {
        let shown = columns(
            &reading(),
            &MonitorItems::default(),
            MonitorStyle::Text,
            false,
            no_history,
        );
        assert_eq!(shown.len(), 2);
        assert_eq!(shown[0].lines, ["CPU 12%", "RAM 48%"]);
        assert_eq!(shown[1].lines, ["↑ 12 KB/s", "↓ 0 KB/s"]);
    }

    #[test]
    fn extra_shares_pair_up_and_a_missing_value_shows_a_dash() {
        let items = MonitorItems {
            gpu: true,
            disk: true,
            network: false,
            ..MonitorItems::default()
        };
        let paired = columns(&reading(), &items, MonitorStyle::Text, false, no_history);
        assert_eq!(paired.len(), 2);
        assert_eq!(paired[1].lines, ["GPU 3%", "SSD —"]);
        let odd = MonitorItems {
            memory: false,
            network: false,
            ..MonitorItems::default()
        };
        let alone = columns(&reading(), &odd, MonitorStyle::Text, false, no_history);
        assert_eq!(alone[0].lines, ["CPU 12%"]);
    }

    #[test]
    fn graphs_put_each_share_over_its_history() {
        let graphs = columns(
            &reading(),
            &MonitorItems::default(),
            MonitorStyle::Graph,
            false,
            |series| vec![series.label().len() as u8; 3],
        );
        assert_eq!(graphs.len(), 3);
        assert_eq!(graphs[0].lines, ["CPU 12%"]);
        assert_eq!(graphs[0].graph.as_deref(), Some(&[3, 3, 3][..]));
        assert_eq!(graphs[2].graph, None);
    }

    #[test]
    fn icons_put_each_value_beside_its_part() {
        let icons = columns(
            &reading(),
            &MonitorItems {
                disk: true,
                ..MonitorItems::default()
            },
            MonitorStyle::Icons,
            false,
            no_history,
        );
        assert_eq!(icons.len(), 4);
        assert_eq!(icons[0].lines, ["12%"]);
        assert_eq!(icons[0].icon, Some(Series::Cpu));
        assert_eq!(icons[2].lines, ["—"]);
        assert_eq!(icons[2].icon, Some(Series::Disk));
        assert_eq!(icons[3].icon, None);
    }

    #[test]
    fn nothing_chosen_shows_nothing() {
        let none = MonitorItems {
            cpu: false,
            memory: false,
            gpu: false,
            disk: false,
            network: false,
        };
        assert!(columns(&reading(), &none, MonitorStyle::Text, false, no_history).is_empty());
    }

    #[test]
    fn history_keeps_the_last_minute() {
        clear();
        for value in 0..(HISTORY as u8 + 5) {
            record(&Reading {
                cpu: Some(value),
                ..Reading::default()
            });
        }
        let cpu = history(Series::Cpu);
        assert_eq!(cpu.len(), HISTORY);
        assert_eq!(cpu.first(), Some(&5));
        assert!(history(Series::Gpu).is_empty());
        clear();
    }
}
