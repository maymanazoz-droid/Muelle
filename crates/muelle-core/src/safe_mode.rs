//! Safe mode: when the dock keeps failing soon after it starts, the next
//! start leaves Muelle's extras off, so a bad feature cannot keep the desktop
//! without a dock. Each start is written down and forgotten once the dock
//! has run for a while or closed normally.

/// Starts closer together than this count as one run of failures, seconds.
pub const WINDOW_SECS: u64 = 300;
/// How long the dock must run before its start is forgotten, seconds.
pub const STABLE_SECS: u64 = 60;
/// Failed starts in a row that turn safe mode on for the next one.
pub const FAILURES: usize = 2;

/// The starts still recorded at `now` (seconds), oldest first, with those
/// outside the window and any from the future (a clock set back) dropped.
#[must_use]
pub fn recent(starts: &[u64], now: u64) -> Vec<u64> {
    let mut recent: Vec<u64> = starts
        .iter()
        .copied()
        .filter(|&start| start <= now && now - start <= WINDOW_SECS)
        .collect();
    recent.sort_unstable();
    recent
}

/// Whether a start at `now` comes after enough recent failures to be safe.
#[must_use]
pub fn needed(starts: &[u64], now: u64) -> bool {
    recent(starts, now).len() >= FAILURES
}

/// The journal's text: one start per line.
#[must_use]
pub fn write(starts: &[u64]) -> String {
    starts.iter().map(|start| format!("{start}\n")).collect()
}

/// Reads the journal, skipping lines that are not numbers.
#[must_use]
pub fn read(text: &str) -> Vec<u64> {
    text.lines()
        .filter_map(|line| line.trim().parse().ok())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn two_failed_starts_in_a_few_minutes_make_the_third_safe() {
        assert!(!needed(&[], 1_000));
        assert!(!needed(&[990], 1_000));
        assert!(needed(&[900, 990], 1_000));
        // Long ago: not a run of failures.
        assert!(!needed(&[100, 200], 1_000));
    }

    #[test]
    fn old_and_future_starts_are_forgotten() {
        assert_eq!(recent(&[100, 800, 2_000, 950], 1_000), [800, 950]);
    }

    #[test]
    fn the_journal_round_trips_and_ignores_junk() {
        let text = write(&[5, 10]);
        assert_eq!(text, "5\n10\n");
        assert_eq!(read(&text), [5, 10]);
        assert_eq!(read("7\nnot a number\n\n 9 \n"), [7, 9]);
    }
}
