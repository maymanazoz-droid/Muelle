//! The month grid of the clock's calendar panel.

/// Days in `month` (1-12) of `year`.
#[must_use]
pub fn days_in_month(year: i32, month: u32) -> u32 {
    match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        _ if (year % 4 == 0 && year % 100 != 0) || year % 400 == 0 => 29,
        _ => 28,
    }
}

/// Day of the week of a date, 0 = Sunday (Sakamoto's method).
#[must_use]
pub fn weekday(year: i32, month: u32, day: u32) -> u32 {
    const OFFSETS: [i32; 12] = [0, 3, 2, 5, 0, 3, 5, 1, 4, 6, 2, 4];
    let year = if month < 3 { year - 1 } else { year };
    let value =
        year + year / 4 - year / 100 + year / 400 + OFFSETS[(month - 1) as usize] + day as i32;
    value.rem_euclid(7) as u32
}

/// Six rows of seven days for the month, weeks starting on `first_day`
/// (0 = Sunday): each cell is the day of the month, or `None` outside it.
#[must_use]
pub fn grid(year: i32, month: u32, first_day: u32) -> [[Option<u32>; 7]; 6] {
    let mut cells = [[None; 7]; 6];
    let lead = (weekday(year, month, 1) + 7 - first_day % 7) % 7;
    for day in 1..=days_in_month(year, month) {
        let index = (lead + day - 1) as usize;
        cells[index / 7][index % 7] = Some(day);
    }
    cells
}

/// The month before or after, as `(year, month)`.
#[must_use]
pub fn step(year: i32, month: u32, by: i32) -> (i32, u32) {
    let index = year * 12 + month as i32 - 1 + by;
    (index.div_euclid(12), (index.rem_euclid(12) + 1) as u32)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn known_weekdays() {
        // 4 December 2026 is a Friday; 1 January 2000 a Saturday.
        assert_eq!(weekday(2026, 12, 4), 5);
        assert_eq!(weekday(2000, 1, 1), 6);
    }

    #[test]
    fn leap_years() {
        assert_eq!(days_in_month(2024, 2), 29);
        assert_eq!(days_in_month(1900, 2), 28);
        assert_eq!(days_in_month(2000, 2), 29);
    }

    #[test]
    fn december_2026_starting_sunday_and_monday() {
        let sunday = grid(2026, 12, 0);
        // 1 December 2026 is a Tuesday.
        assert_eq!(
            sunday[0],
            [None, None, Some(1), Some(2), Some(3), Some(4), Some(5)]
        );
        let monday = grid(2026, 12, 1);
        assert_eq!(monday[0][1], Some(1));
        assert_eq!(monday[4][3], Some(31));
    }

    #[test]
    fn stepping_months_wraps_years() {
        assert_eq!(step(2026, 12, 1), (2027, 1));
        assert_eq!(step(2026, 1, -1), (2025, 12));
    }
}
