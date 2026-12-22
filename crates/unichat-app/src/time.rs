//! Message times as the conversation list shows them.

use jiff::{Timestamp as Instant, Zoned};
use unichat_core::Timestamp;

/// The time for today, the weekday within the last week, or the date.
/// Empty when `at` is outside the supported range.
pub(crate) fn short(at: Timestamp, now: &Zoned) -> String {
    let Ok(instant) = Instant::from_millisecond(at.as_millis()) else {
        return String::new();
    };
    let local = instant.to_zoned(now.time_zone().clone());
    let days = local
        .date()
        .until(now.date())
        .map_or(0, |span| span.get_days());
    let format = match days {
        0 => "%H:%M",
        1..=6 => "%a",
        _ => "%d/%m/%Y",
    };
    local.strftime(format).to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shown(at: &str) -> String {
        let now: Zoned = "2026-03-10T15:00[Europe/Madrid]".parse().unwrap();
        let at: Zoned = format!("{at}[Europe/Madrid]").parse().unwrap();
        short(
            Timestamp::from_millis(at.timestamp().as_millisecond()),
            &now,
        )
    }

    #[test]
    fn shows_time_then_weekday_then_date() {
        assert_eq!(shown("2026-03-10T00:05"), "00:05");
        assert_eq!(shown("2026-03-09T23:59"), "Mon");
        assert_eq!(shown("2026-03-04T10:00"), "Wed");
        assert_eq!(shown("2026-03-03T10:00"), "03/03/2026");
    }

    #[test]
    fn a_message_from_a_clock_ahead_of_ours_shows_its_date() {
        assert_eq!(shown("2026-03-11T10:00"), "11/03/2026");
    }
}
