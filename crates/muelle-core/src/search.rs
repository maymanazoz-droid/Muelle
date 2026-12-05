//! Ranking for Launchpad's search field and Spotlight: what the user typed
//! against app and setting names, as macOS ranks them: an exact name first,
//! then names that start with the query, then a word that starts with it,
//! initials ("vsc" for Visual Studio Code), anywhere in the name, and last
//! the letters in order.

/// How well `name` matches `query`, higher is better; `None` when it does
/// not match. An empty query matches everything equally.
#[must_use]
pub fn score(query: &str, name: &str) -> Option<u32> {
    let query = fold(query.trim());
    if query.is_empty() {
        return Some(0);
    }
    let name = fold(name);
    // Shorter names win ties: "Code" before "Code Insiders".
    let brevity = 64_u32.saturating_sub(name.chars().count() as u32);
    if name == query {
        return Some(10_000);
    }
    if name.starts_with(&query) {
        return Some(8_000 + brevity);
    }
    let words: Vec<&str> = name
        .split(|c: char| !c.is_alphanumeric())
        .filter(|word| !word.is_empty())
        .collect();
    if words.iter().any(|word| word.starts_with(&query)) {
        return Some(6_000 + brevity);
    }
    let initials: String = words
        .iter()
        .filter_map(|word| word.chars().next())
        .collect();
    if query.chars().count() >= 2 && initials.starts_with(&query) {
        return Some(5_000 + brevity);
    }
    if let Some(at) = name.find(&query) {
        return Some(4_000 - (at as u32).min(1_000) + brevity / 2);
    }
    // Letters scattered through a name are a weak match: only for a longer
    // query, starting a word, with few letters skipped. "chr" finds Chrome,
    // not Character Map, Task Scheduler or ArtCraft Launcher.
    let length = query.chars().count() as u32;
    let first = query.chars().next()?;
    if length < MIN_SCATTERED || !words.iter().any(|word| word.starts_with(first)) {
        return None;
    }
    subsequence(&query, &name)
        .filter(|&gaps| gaps <= length)
        .map(|gaps| 1_000_u32.saturating_sub(gaps * 10) + brevity / 4)
}

/// The shortest query that may match letters scattered through a name.
const MIN_SCATTERED: u32 = 4;

/// The letters of `query` in order within `name`: the number of skipped
/// characters, or `None`.
fn subsequence(query: &str, name: &str) -> Option<u32> {
    let mut gaps = 0;
    let mut chars = name.chars();
    for wanted in query.chars() {
        loop {
            match chars.next() {
                Some(c) if c == wanted => break,
                Some(_) => gaps += 1,
                None => return None,
            }
        }
    }
    Some(gaps)
}

/// Lower case without the accents common in app names ("é" matches "e").
fn fold(text: &str) -> String {
    text.chars()
        .flat_map(char::to_lowercase)
        .map(|c| match c {
            'á' | 'à' | 'â' | 'ä' | 'ã' | 'å' => 'a',
            'é' | 'è' | 'ê' | 'ë' => 'e',
            'í' | 'ì' | 'î' | 'ï' => 'i',
            'ó' | 'ò' | 'ô' | 'ö' | 'õ' => 'o',
            'ú' | 'ù' | 'û' | 'ü' => 'u',
            'ñ' => 'n',
            'ç' => 'c',
            other => other,
        })
        .collect()
}

/// The indexes of `names` that match `query`, best first, at most `limit`.
/// Equal scores keep the names' order (alphabetical in Launchpad).
#[must_use]
pub fn rank<'a>(names: impl IntoIterator<Item = &'a str>, query: &str, limit: usize) -> Vec<usize> {
    let mut scored: Vec<(u32, usize)> = names
        .into_iter()
        .enumerate()
        .filter_map(|(index, name)| score(query, name).map(|score| (score, index)))
        .collect();
    scored.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
    scored.truncate(limit);
    scored.into_iter().map(|(_, index)| index).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const APPS: [&str; 6] = [
        "Calculator",
        "Visual Studio Code",
        "Code Insiders",
        "Microsoft Edge",
        "Notepad",
        "Café Manager",
    ];

    #[test]
    fn exact_then_prefix_then_word_then_initials_then_substring() {
        assert!(score("notepad", "Notepad") > score("note", "Notepad"));
        assert!(score("note", "Notepad") > score("edge", "Microsoft Edge"));
        assert!(score("edge", "Microsoft Edge") > score("vsc", "Visual Studio Code"));
        assert!(score("vsc", "Visual Studio Code") > score("soft", "Microsoft Edge"));
        assert!(score("soft", "Microsoft Edge") > score("mse", "Microsoft Edge"));
    }

    #[test]
    fn a_short_query_matches_name_and_word_starts_not_scattered_letters() {
        let apps = [
            "Character Map",
            "Task Scheduler",
            "ArtCraft Launcher",
            "Google Chrome",
            "Chrome",
        ];
        assert_eq!(rank(apps, "chr", 10), vec![4, 3]);
    }

    #[test]
    fn a_longer_query_still_forgives_a_few_skipped_letters() {
        assert!(score("ntpd", "Notepad").is_some());
        assert_eq!(score("ntpd", "Microsoft Edge"), None);
        assert_eq!(score("crmp", "Character Map"), None);
    }

    #[test]
    fn no_match_is_none() {
        assert_eq!(score("xyz", "Notepad"), None);
    }

    #[test]
    fn empty_query_keeps_everything_in_order() {
        assert_eq!(rank(APPS, "  ", 10), vec![0, 1, 2, 3, 4, 5]);
    }

    #[test]
    fn shorter_names_win_ties() {
        assert_eq!(rank(APPS, "code", 2), vec![2, 1]);
    }

    #[test]
    fn accents_and_case_are_ignored() {
        assert_eq!(rank(APPS, "CAFE", 1), vec![5]);
    }

    #[test]
    fn limit_applies() {
        assert_eq!(rank(APPS, "e", 3).len(), 3);
    }
}
