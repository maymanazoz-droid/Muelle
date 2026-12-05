//! Which notification icons the menu bar lists, and under what name.
//!
//! Windows keeps a settings entry for every icon an app ever showed, so the
//! list holds apps long closed, the same app several times, and tooltips
//! that are status text or nothing at all. Only icons whose app is there
//! now are listed, once per app and name, named by their tooltip when it
//! reads as a name and by their program otherwise.

/// One entry of Windows' notification icon settings.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Candidate {
    pub id: u64,
    /// The program's full path, as Windows saved it.
    pub executable: Option<String>,
    /// The tooltip the app first set.
    pub tooltip: Option<String>,
    /// The icon, or at least its app, is there now.
    pub alive: bool,
}

/// Longest name shown; longer tooltips are status text cut short.
const MAX_NAME: usize = 40;

/// The tooltip's first line when it reads as a name; the program's name
/// otherwise. `None` when neither gives one.
#[must_use]
pub fn display_name(tooltip: Option<&str>, executable: Option<&str>) -> Option<String> {
    tooltip
        .and_then(clean_tooltip)
        .or_else(|| executable.and_then(program_name))
}

fn clean_tooltip(tooltip: &str) -> Option<String> {
    let line = tooltip
        .lines()
        .map(str::trim)
        .find(|line| !line.is_empty())?;
    let words: Vec<&str> = line
        .split(|c: char| c.is_whitespace() || c.is_control())
        .filter(|word| !word.is_empty())
        .collect();
    let text = words.join(" ");
    if !text.chars().any(char::is_alphabetic) || looks_like_identifier(&text) {
        return None;
    }
    if text.chars().count() <= MAX_NAME {
        return Some(text);
    }
    let cut: String = text.chars().take(MAX_NAME - 1).collect();
    Some(format!("{}…", cut.trim_end()))
}

/// A GUID, a hash or a resource reference rather than words.
fn looks_like_identifier(text: &str) -> bool {
    let bare = text.trim_matches(['{', '}', '(', ')']);
    let hex = bare
        .chars()
        .filter(|c| c.is_ascii_hexdigit() || *c == '-')
        .count();
    (bare.len() >= 16 && hex == bare.len())
        || text.starts_with('@')
        || (text.contains(".dll,") || text.contains(".exe,"))
}

fn program_name(executable: &str) -> Option<String> {
    let file = executable.rsplit(['\\', '/']).next()?;
    let stem = file.rsplit_once('.').map_or(file, |(stem, _)| stem).trim();
    (!stem.is_empty()).then(|| stem.to_owned())
}

/// The entries to list, by index into `candidates`, with their names:
/// live ones only, one per program and name, sorted by name.
#[must_use]
pub fn select(candidates: &[Candidate]) -> Vec<(usize, String)> {
    let mut chosen: Vec<(usize, String)> = Vec::new();
    let mut seen: Vec<(String, String)> = Vec::new();
    let mut order: Vec<usize> = (0..candidates.len()).collect();
    // The same choice whatever order the registry lists them in.
    order.sort_by_key(|&index| candidates[index].id);
    for index in order {
        let candidate = &candidates[index];
        if !candidate.alive {
            continue;
        }
        let Some(name) = display_name(
            candidate.tooltip.as_deref(),
            candidate.executable.as_deref(),
        ) else {
            continue;
        };
        let key = (
            candidate
                .executable
                .as_deref()
                .unwrap_or_default()
                .replace('/', "\\")
                .to_lowercase(),
            name.to_lowercase(),
        );
        if seen.contains(&key) {
            continue;
        }
        seen.push(key);
        chosen.push((index, name));
    }
    chosen.sort_by_key(|(_, name)| name.to_lowercase());
    chosen
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(id: u64, executable: &str, tooltip: &str, alive: bool) -> Candidate {
        Candidate {
            id,
            executable: (!executable.is_empty()).then(|| executable.to_owned()),
            tooltip: (!tooltip.is_empty()).then(|| tooltip.to_owned()),
            alive,
        }
    }

    /// Entries like those of a laptop with forty saved icons.
    fn laptop() -> Vec<Candidate> {
        vec![
            entry(
                9,
                r"C:\Program Files\Docker\Docker\Docker Desktop.exe",
                "Docker Desktop is running",
                true,
            ),
            entry(
                3,
                r"C:\Program Files\HWiNFO64\HWiNFO64.EXE",
                "HWiNFO64\nCPU 45 °C",
                true,
            ),
            entry(
                14,
                r"C:\Users\u\AppData\Local\ivariqo\ivariqo_app.exe",
                "",
                true,
            ),
            entry(
                15,
                r"C:\Users\u\AppData\Local\ivariqo\ivariqo_app.exe",
                "",
                true,
            ),
            entry(
                16,
                r"C:\Users\u\AppData\Local\ivariqo\IVARIQO_APP.exe",
                "   ",
                true,
            ),
            entry(
                20,
                r"C:\Windows\explorer.exe",
                "{7820AE78-23E3-4229-82C1-E41CB67D5B9C}",
                true,
            ),
            entry(21, r"C:\Windows\explorer.exe", "", true),
            entry(
                30,
                r"C:\Program Files\obs-studio\bin\64bit\obs64.exe",
                "OBS Studio",
                false,
            ),
            entry(
                31,
                r"C:\Users\u\AppData\Local\Programs\Ollama\ollama app.exe",
                "Ollama",
                true,
            ),
            entry(
                32,
                r"C:\Program Files\Notion\Notion.exe",
                "@%SystemRoot%\\system32\\shell32.dll,-123",
                true,
            ),
            entry(33, r"C:\Program Files\FDM\fdm.exe", "12 %", true),
            entry(34, "", "", true),
        ]
    }

    #[test]
    fn lists_running_apps_once_each_by_their_name() {
        let candidates = laptop();
        let names: Vec<String> = select(&candidates)
            .into_iter()
            .map(|(_, name)| name)
            .collect();
        assert_eq!(
            names,
            [
                "Docker Desktop is running",
                "explorer",
                "fdm",
                "HWiNFO64",
                "ivariqo_app",
                "Notion",
                "Ollama",
            ]
        );
    }

    #[test]
    fn a_closed_app_is_not_listed() {
        let candidates = laptop();
        assert!(
            select(&candidates)
                .iter()
                .all(|(index, _)| candidates[*index].id != 30)
        );
    }

    #[test]
    fn duplicates_keep_the_same_entry_in_any_order() {
        let mut candidates = laptop();
        let first: Vec<u64> = select(&candidates)
            .iter()
            .map(|(i, _)| candidates[*i].id)
            .collect();
        candidates.reverse();
        let again: Vec<u64> = select(&candidates)
            .iter()
            .map(|(i, _)| candidates[*i].id)
            .collect();
        assert_eq!(first, again);
        assert!(first.contains(&14) && !first.contains(&15) && !first.contains(&16));
    }

    #[test]
    fn long_status_tooltips_are_cut() {
        let name = display_name(Some(&"Syncing ".repeat(20)), None).unwrap_or_default();
        assert!(name.chars().count() <= MAX_NAME && name.ends_with('…'));
        assert_eq!(display_name(None, None), None);
        assert_eq!(
            display_name(Some("7820AE7823E3422982C1E41CB67D5B9C"), Some("a.exe")),
            Some("a".to_owned())
        );
    }
}
