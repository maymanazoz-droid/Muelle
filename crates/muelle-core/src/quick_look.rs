//! Quick Look's decisions that need no window: when Space in Explorer is
//! Quick Look's and when it is part of a name being typed, how big the
//! preview is, and the line under it.

/// After a letter typed in Explorer's list (to jump to a name), a Space
/// this soon belongs to that name, not to Quick Look.
pub const TYPING_MS: u32 = 1_000;

/// Whether a Space at `now` opens Quick Look, given when a character was
/// last typed (both from the system's millisecond tick, which wraps).
#[must_use]
pub const fn space_opens(last_typed: Option<u32>, now: u32) -> bool {
    match last_typed {
        Some(typed) => now.wrapping_sub(typed) >= TYPING_MS,
        None => true,
    }
}

/// `width` × `height` scaled to fit `max_width` × `max_height`, keeping its
/// proportions; never enlarged past twice its size, so a small icon is
/// not blown up into a blur.
#[must_use]
pub fn fit(width: f32, height: f32, max_width: f32, max_height: f32) -> (f32, f32) {
    if width <= 0.0 || height <= 0.0 {
        return (0.0, 0.0);
    }
    let scale = (max_width / width).min(max_height / height).min(2.0);
    ((width * scale).round(), (height * scale).round())
}

/// A file's size as Finder writes it, in powers of 1000: "812 bytes",
/// "4 KB", "2.4 MB", "1.06 GB".
#[must_use]
pub fn size_text(bytes: u64) -> String {
    const UNITS: [&str; 4] = ["KB", "MB", "GB", "TB"];
    if bytes < 1_000 {
        return if bytes == 1 {
            "1 byte".to_owned()
        } else {
            format!("{bytes} bytes")
        };
    }
    let mut value = bytes as f64 / 1_000.0;
    let mut unit = 0;
    while value >= 999.5 && unit + 1 < UNITS.len() {
        value /= 1_000.0;
        unit += 1;
    }
    let text = match unit {
        0 => format!("{value:.0}"),
        1 => format!("{value:.1}"),
        _ => format!("{value:.2}"),
    };
    let text = if text.contains('.') {
        text.trim_end_matches('0').trim_end_matches('.').to_owned()
    } else {
        text
    };
    format!("{text} {}", UNITS[unit])
}

/// The line under the preview: the extension in capitals and the size,
/// or "Folder".
#[must_use]
pub fn details(path: &str, bytes: Option<u64>, folder: bool) -> String {
    if folder {
        return "Folder".to_owned();
    }
    let name = path.rsplit(['\\', '/']).next().unwrap_or(path);
    let kind = name
        .rsplit_once('.')
        .filter(|(stem, extension)| !stem.is_empty() && !extension.is_empty())
        .map(|(_, extension)| extension.to_uppercase());
    match (kind, bytes) {
        (Some(kind), Some(bytes)) => format!("{kind} · {}", size_text(bytes)),
        (Some(kind), None) => kind,
        (None, Some(bytes)) => size_text(bytes),
        (None, None) => String::new(),
    }
}

/// The name shown over the details: the last part of the path.
#[must_use]
pub fn file_name(path: &str) -> &str {
    path.trim_end_matches(['\\', '/'])
        .rsplit(['\\', '/'])
        .next()
        .unwrap_or(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn space_waits_for_typing_to_stop() {
        assert!(space_opens(None, 50));
        assert!(!space_opens(Some(1_000), 1_500));
        assert!(space_opens(Some(1_000), 2_000));
        // The tick wraps after 49.7 days.
        assert!(!space_opens(Some(u32::MAX - 100), 200));
        assert!(space_opens(Some(u32::MAX - 100), 2_000));
    }

    #[test]
    fn previews_keep_their_proportions() {
        assert_eq!(fit(4000.0, 3000.0, 560.0, 420.0), (560.0, 420.0));
        assert_eq!(fit(1000.0, 3000.0, 560.0, 420.0), (140.0, 420.0));
        assert_eq!(fit(100.0, 100.0, 560.0, 420.0), (200.0, 200.0));
        assert_eq!(fit(0.0, 10.0, 560.0, 420.0), (0.0, 0.0));
    }

    #[test]
    fn sizes_read_as_finder_writes_them() {
        assert_eq!(size_text(0), "0 bytes");
        assert_eq!(size_text(1), "1 byte");
        assert_eq!(size_text(812), "812 bytes");
        assert_eq!(size_text(4_096), "4 KB");
        assert_eq!(size_text(2_400_000), "2.4 MB");
        assert_eq!(size_text(1_060_000_000), "1.06 GB");
        assert_eq!(size_text(999_999), "1 MB");
    }

    #[test]
    fn details_name_the_kind() {
        assert_eq!(
            details(r"C:\Photos\beach.jpeg", Some(2_400_000), false),
            "JPEG · 2.4 MB"
        );
        assert_eq!(details(r"C:\Photos", None, true), "Folder");
        assert_eq!(details(r"C:\notes\.gitignore", Some(12), false), "12 bytes");
        assert_eq!(file_name(r"C:\Photos\beach.jpeg"), "beach.jpeg");
        assert_eq!(file_name(r"C:\Photos\"), "Photos");
    }
}
