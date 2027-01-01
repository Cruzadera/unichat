//! Message times as the conversation list and the timeline show them.

use jiff::{Timestamp as Instant, Zoned, civil::Date, tz::TimeZone};
use unichat_core::Timestamp;

/// `None` when `at` is outside the supported range.
fn local(at: Timestamp, zone: &TimeZone) -> Option<Zoned> {
    let instant = Instant::from_millisecond(at.as_millis()).ok()?;
    Some(instant.to_zoned(zone.clone()))
}

fn days_before(date: Date, now: &Zoned) -> i32 {
    date.until(now.date()).map_or(0, |span| span.get_days())
}

/// The time for today, the weekday within the last week, or the date.
/// Empty when `at` is outside the supported range.
pub(crate) fn short(at: Timestamp, now: &Zoned) -> String {
    let Some(local) = local(at, now.time_zone()) else {
        return String::new();
    };
    let format = match days_before(local.date(), now) {
        0 => "%H:%M",
        1..=6 => "%a",
        _ => "%d/%m/%Y",
    };
    local.strftime(format).to_string()
}

/// The present, as messages are dated.
pub(crate) fn now() -> Timestamp {
    Timestamp::from_millis(Instant::now().as_millisecond())
}

/// The time of day, empty outside the supported range.
pub(crate) fn clock(at: Timestamp, now: &Zoned) -> String {
    local(at, now.time_zone())
        .map(|local| local.strftime("%H:%M").to_string())
        .unwrap_or_default()
}

/// The day `at` falls on, to tell days apart.
pub(crate) fn date(at: Timestamp, now: &Zoned) -> Option<Date> {
    local(at, now.time_zone()).map(|local| local.date())
}

/// The heading over the messages of one day.
pub(crate) fn day(date: Date, now: &Zoned) -> String {
    match days_before(date, now) {
        0 => "Today".into(),
        1 => "Yesterday".into(),
        _ => date.strftime("%d/%m/%Y").to_string(),
    }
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
    fn days_are_headed_today_yesterday_or_by_date() {
        let now: Zoned = "2026-03-10T15:00[Europe/Madrid]".parse().unwrap();
        let headed = |date: &str| day(date.parse().unwrap(), &now);
        assert_eq!(headed("2026-03-10"), "Today");
        assert_eq!(headed("2026-03-09"), "Yesterday");
        assert_eq!(headed("2026-03-08"), "08/03/2026");
    }

    #[test]
    fn a_message_from_a_clock_ahead_of_ours_shows_its_date() {
        assert_eq!(shown("2026-03-11T10:00"), "11/03/2026");
    }
}
