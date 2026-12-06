//! Canonical game month. The game world is fixed to March 2026, 31 days.
//! Each in-game day is 24 hours of active play; pause freezes the calendar.

pub const YEAR: i32 = 2026;
pub const MONTH: u8 = 3;
pub const DAYS: u8 = 31;

pub fn date_label(day: u8) -> String {
    format!("{YEAR}-{MONTH:02}-{:02}", day.clamp(1, DAYS))
}

pub fn day_from_iso(value: &str) -> Option<u8> {
    let mut parts = value.split('-');
    let year = parts.next()?.parse::<i32>().ok()?;
    let month = parts.next()?.parse::<u8>().ok()?;
    let day = parts.next()?.parse::<u8>().ok()?;
    (year == YEAR && month == MONTH && (1..=DAYS).contains(&day)).then_some(day)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn canonical_month_is_march_2026() {
        assert_eq!(date_label(1), "2026-03-01");
        assert_eq!(date_label(31), "2026-03-31");
        assert_eq!(day_from_iso("2026-03-17"), Some(17));
        assert_eq!(day_from_iso("2026-04-01"), None);
    }
}
