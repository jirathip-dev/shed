pub(crate) const DAY: u64 = 86_400;

const MONTHS: [&str; 12] = [
    "jan", "feb", "mar", "apr", "may", "jun", "jul", "aug", "sep", "oct", "nov", "dec",
];

/// The time `text` names, seen at `now`, all in UTC: unix seconds, `3pm` or `3:30pm` (the next such time),
/// `Nov 16 at 2am` (the nearest such date), `in 2h 5m` or `2026-12-07T01:59:59.7+00:00`; a trailing `(UTC)`,
/// `Z` or `+00:00` is allowed, another zone is not.
#[must_use]
pub fn when(text: &str, now: u64) -> Option<u64> {
    let text = text.trim().trim_end_matches('.').to_ascii_lowercase();
    let text = text
        .strip_suffix("(utc)")
        .map_or(text.as_str(), str::trim_end);
    if let Ok(secs) = text.parse() {
        return Some(secs);
    }
    if let Some(span) = text.strip_prefix("in ") {
        return after(span, now);
    }
    if let Some(at) = iso(text) {
        return Some(at);
    }
    let (date, time) = (text.rsplit_once(" at ")).map_or((None, text), |(d, t)| (Some(d), t));
    let secs = clock(time)?;
    let Some(date) = date else {
        let t = now - now % DAY + secs;
        return Some(if t < now { t + DAY } else { t });
    };
    let (month, day) = date.split_once(' ')?;
    let month = u64::try_from(MONTHS.iter().position(|m| *m == month)?).ok()? + 1;
    let day = day.trim().parse().ok().filter(|d| (1..=31).contains(d))?;
    let year = 1970 + now / 31_556_952;
    (year - 1..=year + 1)
        .filter_map(|y| Some(civil_days(y, month, day)? * DAY + secs))
        .find(|t| t + DAY >= now)
}

const MONTH_NAMES: [&str; 12] = [
    "january",
    "february",
    "march",
    "april",
    "may",
    "june",
    "july",
    "august",
    "september",
    "october",
    "november",
    "december",
];

const UNITS: [&str; 20] = [
    "d", "day", "days", "h", "hr", "hrs", "hour", "hours", "m", "min", "mins", "minute", "minutes",
    "s", "sec", "secs", "second", "seconds", "week", "weeks",
];

const ZONES: [&str; 13] = [
    "utc", "gmt", "est", "edt", "cst", "cdt", "mst", "mdt", "pst", "pdt", "bst", "cet", "cest",
];

const AREAS: [&str; 11] = [
    "africa",
    "america",
    "antarctica",
    "arctic",
    "asia",
    "atlantic",
    "australia",
    "etc",
    "europe",
    "indian",
    "pacific",
];

const LONGEST: usize = 64;

/// The time `text` starts with, as written and without what follows it: one `when` reads, or one that only a person
/// can, such as `3:05 PM`, `Dec 28th, 2026 6:47 PM`, `3pm (Asia/Bangkok)` or `in 4 hours`. Words right after a time
/// may change it (`3pm local time`), so there it is none, unless it is a full timestamp.
#[must_use]
pub fn time_at_start(text: &str) -> Option<&str> {
    let text = text.trim_start();
    let ends = text.char_indices().map(|(i, c)| i + c.len_utf8());
    let ends: Vec<_> = ends.take(LONGEST).collect();
    let mut cuts = ends.iter().rev().filter_map(|i| text.split_at_checked(*i));
    let word = char::is_alphanumeric;
    cuts.find(|(time, rest)| {
        let whole = time.ends_with(')') || (time.ends_with(word) && !rest.starts_with(word));
        whole && (instant(time) || (names_time(time) && ended(rest)))
    })
    .map(|(time, _)| time)
}

fn instant(text: &str) -> bool {
    let text = text.to_ascii_lowercase();
    let digits = |c: char| c.is_ascii_digit();
    let stamp = |c: char| digits(c) || "-:.+tz".contains(c);
    (text.len() == 10 && text.chars().all(digits))
        || (text.chars().all(stamp) && iso(&text).is_some())
}

fn ended(rest: &str) -> bool {
    let rest = rest.trim_start();
    let more = |r: &str| r.trim_start().starts_with(|c: char| c.is_ascii_digit());
    match rest.strip_prefix(',') {
        Some(r) => !more(r),
        None => {
            rest.is_empty()
                || rest.starts_with("or ")
                || rest.starts_with(|c| ".;!?\"'`)]}<|\\\u{b7}".contains(c))
        }
    }
}

fn names_time(text: &str) -> bool {
    let text = text.to_ascii_lowercase();
    if let Some(span) = text.strip_prefix("in ") {
        return names_span(span);
    }
    let offset = |c: char| c.is_ascii_digit() || "-:.+".contains(c);
    if let Some((time, tail)) = text.split_at_checked(19)
        && iso(&format!("{time}z")).is_some()
    {
        return tail.chars().all(offset);
    }
    let mut words = words(&text).peekable();
    let month = |w: &&str| w.len() >= 3 && MONTH_NAMES.iter().any(|m| m.starts_with(w));
    let dated = words.next_if(month).is_some();
    if dated {
        let day = words.next().unwrap_or_default();
        let day = ["st", "nd", "rd", "th"]
            .iter()
            .find_map(|s| day.strip_suffix(s))
            .unwrap_or(day);
        if !(1..=31).contains(&number(day).unwrap_or(0)) {
            return false;
        }
        words.next_if(|w| w.len() == 4 && number(w).is_some());
    }
    let at = dated && words.next_if_eq(&"at").is_some();
    let Some(time) = words.next() else {
        return dated && !at;
    };
    let half = words
        .next_if(|w| matches!(*w, "am" | "pm"))
        .unwrap_or_default();
    let named = clock(&format!("{time}{half}")).is_some() || (half.is_empty() && day_clock(time));
    named && words.next().is_none_or(names_zone) && words.next().is_none()
}

fn words(text: &str) -> impl Iterator<Item = &str> {
    text.split(|c: char| c.is_whitespace() || c == ',')
        .filter(|w| !w.is_empty())
}

fn number(text: &str) -> Option<u64> {
    let digits = text.len() <= 4 && text.chars().all(|c| c.is_ascii_digit());
    digits.then(|| text.parse().ok())?
}

fn names_span(span: &str) -> bool {
    let mut parts = words(span).filter(|w| *w != "and").peekable();
    let some = parts.peek().is_some();
    while let Some(part) = parts.next() {
        let unit = part.trim_start_matches(|c: char| c.is_ascii_digit());
        let count = part.strip_suffix(unit).and_then(number);
        let unit = if unit.is_empty() {
            parts.next().unwrap_or_default()
        } else {
            unit
        };
        if count.is_none() || !UNITS.contains(&unit) {
            return false;
        }
    }
    some
}

fn day_clock(time: &str) -> bool {
    let parts: Option<Vec<_>> = time.split(':').map(number).collect();
    match parts.as_deref() {
        Some([h, rest @ ..]) => {
            *h < 24 && matches!(rest.len(), 1 | 2) && rest.iter().all(|n| *n < 60)
        }
        _ => false,
    }
}

fn names_zone(zone: &str) -> bool {
    let zone = zone
        .strip_prefix('(')
        .and_then(|z| z.strip_suffix(')'))
        .unwrap_or(zone);
    let offset = zone.trim_start_matches("utc").trim_start_matches("gmt");
    let offset = offset.strip_prefix(['+', '-']);
    let place = |c: char| c.is_ascii_lowercase() || "_-/".contains(c);
    ZONES.contains(&zone)
        || offset.is_some_and(|o| o.split(':').all(|n| number(n).is_some()))
        || (zone.split_once('/')).is_some_and(|(a, p)| AREAS.contains(&a) && p.chars().all(place))
}

fn clock(time: &str) -> Option<u64> {
    let (time, half) = match time.strip_suffix("pm") {
        Some(t) => (t, 12),
        None => (time.strip_suffix("am")?, 0),
    };
    let (h, m) = time.split_once(':').unwrap_or((time, "0"));
    let (h, m): (u64, u64) = (h.parse().ok()?, m.parse().ok()?);
    (h <= 12 && m < 60).then_some((h % 12 + half) * 3600 + m * 60)
}

fn after(span: &str, now: u64) -> Option<u64> {
    span.split_whitespace().try_fold(now, |t, part| {
        let unit = part.trim_start_matches(|c: char| c.is_ascii_digit());
        let n: u64 = part.strip_suffix(unit)?.parse().ok()?;
        let secs = match unit {
            "d" => DAY,
            "h" => 3600,
            "m" => 60,
            "s" => 1,
            _ => return None,
        };
        t.checked_add(n.checked_mul(secs)?)
    })
}

pub(crate) fn iso(text: &str) -> Option<u64> {
    let (date, time) = text.split_once('t')?;
    let time = (time.strip_suffix('z')).or_else(|| time.strip_suffix("+00:00"))?;
    let time = time.split_once('.').map_or(time, |(t, _)| t);
    let numbers =
        |text: &str, sep| -> Option<Vec<u64>> { text.split(sep).map(|n| n.parse().ok()).collect() };
    let (date, time) = (numbers(date, '-')?, numbers(time, ':')?);
    let ([y, mo, d], [h, mi, s]) = (
        <[u64; 3]>::try_from(date).ok()?,
        <[u64; 3]>::try_from(time).ok()?,
    );
    let valid =
        y >= 1970 && (1..=12).contains(&mo) && (1..=31).contains(&d) && h < 24 && mi < 60 && s < 61;
    valid.then_some(())?;
    Some(civil_days(y, mo, d)? * DAY + h * 3600 + mi * 60 + s)
}

fn civil_days(y: u64, m: u64, d: u64) -> Option<u64> {
    let y = if m <= 2 { y - 1 } else { y };
    let doy = (153 * ((m + 9) % 12) + 2) / 5 + d - 1;
    let doe = (y % 400) * 365 + (y % 400) / 4 - (y % 400) / 100 + doy;
    ((y / 400) * 146_097 + doe).checked_sub(719_468)
}

/// `at` (unix seconds) as `YYYY-MM-DD HH:MM UTC`.
#[must_use]
pub fn stamp(at: u64) -> String {
    let days = at / DAY + 719_468;
    let doe = days % 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = days / 146_097 * 400 + yoe + u64::from(m <= 2);
    let (hour, minute) = (at % DAY / 3600, at % 3600 / 60);
    format!("{y:04}-{m:02}-{d:02} {hour:02}:{minute:02} UTC")
}

#[cfg(test)]
mod tests {
    use super::{DAY, civil_days, iso, stamp, time_at_start, when};
    use crate::{EndPhase, day_start};

    fn day(y: u64, m: u64, d: u64) -> u64 {
        civil_days(y, m, d).unwrap_or(u64::MAX) * DAY
    }

    #[test]
    fn a_time_is_cut_from_the_text_after_it() {
        for time in [
            "2099-01-01T00:00:00Z",
            "2099-01-01T00:00:00.719+00:00",
            "1763000000",
        ] {
            for rest in [
                "",
                ".",
                " INTERNAL quiz",
                "\",\"x\":1",
                " or try again at noon",
            ] {
                assert_eq!(
                    time_at_start(&format!("{time}{rest}")),
                    Some(time),
                    "{rest}"
                );
            }
        }
        for time in [
            "3pm",
            "3 PM",
            "3:05 PM",
            "15:05",
            "3pm (UTC)",
            "3pm (Asia/Bangkok)",
            "3pm PST",
            "8am UTC+7",
            "Dec 23 at 8am (UTC+7)",
            "December 23",
            "Dec 28th, 2026 6:47 PM",
            "2099-01-01T00:00:00+07:00",
            "in 2h 5m",
            "in 4 hours",
            "in 1 day, 2 hours and 5 minutes",
        ] {
            for rest in [
                "",
                ".",
                " or upgrade",
                ", then go on",
                ". INTERNAL",
                "\",\"x\":1",
            ] {
                assert_eq!(
                    time_at_start(&format!("{time}{rest}")),
                    Some(time),
                    "{rest}"
                );
            }
            assert_eq!(time_at_start(&format!("{time} INTERNAL")), None, "{time}");
        }
    }

    #[test]
    fn a_timestamp_s_fraction_and_zone_hold_no_other_text() {
        for rest in [".INTERNAL", ".5 INTERNAL quiz", ".INTERNALz"] {
            let text = format!("2099-01-01T00:00:00{rest}");
            let time = time_at_start(&text);
            assert!(time.is_none_or(|t| !t.contains("INTERNAL")), "{time:?}");
            assert_eq!(time.and_then(|t| when(t, 0)), None, "{text}");
        }
    }

    #[test]
    fn a_text_that_starts_with_no_time_or_a_changed_one_gives_none() {
        for text in [
            "",
            "the help desk. INTERNAL",
            "noon",
            "a moment",
            "in a moment",
            "in 3 tries",
            "in ",
            "in 2h, 5 INTERNAL",
            "3",
            "13:00pm",
            "3pm local time",
            "3pm (INTERNAL)",
            "3pmish",
            "Dec",
            "Dec 45",
            "Dec 23 at",
            "Dec 28th, 2026 6:47 PM INTERNAL",
            "17630000001",
            "\u{0e40}\u{0e27}\u{0e25}\u{0e32} 3pm",
        ] {
            assert_eq!(time_at_start(text), None, "{text}");
        }
    }

    #[test]
    fn when_reads_its_four_forms_in_utc() {
        let now = day(2026, 11, 10) + 9 * 3600;
        assert_eq!(day(1970, 1, 1), 0);
        assert_eq!(when("1763000000", now), Some(1_763_000_000));
        assert_eq!(
            when("Nov 16 at 2am (UTC)", now),
            Some(day(2026, 11, 16) + 2 * 3600)
        );
        assert_eq!(
            when("3:30pm (UTC)", now),
            Some(day(2026, 11, 10) + 15 * 3600 + 1800)
        );
        assert_eq!(
            when("4:59am (UTC)", now),
            Some(day(2026, 11, 11) + 4 * 3600 + 59 * 60)
        );
        assert_eq!(when("3pm.", now), Some(day(2026, 11, 10) + 15 * 3600));
        assert_eq!(
            when("Jan 2 at 12am (UTC)", day(2026, 12, 30)),
            Some(day(2027, 1, 2))
        );
        assert_eq!(when("in 2h 5m", now), Some(now + 2 * 3600 + 5 * 60));
        let iso = day(2026, 12, 7) + 3600 + 59 * 60 + 59;
        assert_eq!(when("2026-12-07T01:59:59.719819+00:00", now), Some(iso));
        assert_eq!(when("2026-12-07T01:59:59Z", now), Some(iso));
        assert_eq!(when("2026-12-07T01:59:59+07:00", now), None);
        assert_eq!(when("Nov 16 at 2am (Asia/Bangkok)", now), None);
        assert_eq!(when("13:00pm", now), None);
        assert_eq!(when("in 2 weeks", now), None);
        assert_eq!(when("soon", now), None);
    }

    #[test]
    fn an_end_date_is_ending_from_the_day_before_and_ended_from_the_date() {
        let end = day(2027, 1, 1);
        assert_eq!(day_start("2027-01-01"), Some(end));
        for bad in [
            "2027-1-1",
            "2027-13-01",
            "01-01-2027",
            "2027-01-01T00:00:00Z",
            "soon",
        ] {
            assert_eq!(day_start(bad), None, "{bad}");
        }
        assert_eq!(EndPhase::of(end, end - DAY - 1), EndPhase::Ends);
        assert_eq!(EndPhase::of(end, end - DAY), EndPhase::Ending);
        assert_eq!(EndPhase::of(end, end - 1), EndPhase::Ending);
        assert_eq!(EndPhase::of(end, end), EndPhase::Ended);
    }

    #[test]
    fn a_stamp_reads_back_as_its_minute() {
        assert_eq!(stamp(0), "1970-01-01 00:00 UTC");
        assert_eq!(stamp(1_798_181_948), "2026-12-25 06:59 UTC");
        for d in (0..60_000).step_by(7).chain([11_016, 11_017, 20_512]) {
            let at = d * DAY + (d * 61) % DAY;
            let read = stamp(at).replace(" UTC", "").replace(' ', "t");
            assert_eq!(iso(&format!("{read}:00z")), Some(at - at % 60), "{at}");
        }
    }

    #[test]
    fn when_holds_its_edges() {
        let nine = day(2026, 11, 10) + 9 * 3600;
        assert_eq!(when("9am", nine), Some(nine));
        assert_eq!(when("3:60pm", nine), None);
        assert_eq!(when("in 1d 30s", nine), Some(nine + DAY + 30));
        assert_eq!(
            when("Nov 9 at 10pm", nine),
            Some(day(2026, 11, 9) + 22 * 3600)
        );
        assert_eq!(
            when("Dec 31 at 11pm", day(2027, 1, 1) + 3600),
            Some(day(2026, 12, 31) + 23 * 3600)
        );
        assert_eq!(when("2026-12-07T23:59:60Z", nine), Some(day(2026, 12, 8)));
        for bad in [
            "2026-12-07T24:00:00Z",
            "2026-12-07T00:60:00Z",
            "2026-12-07T00:00:61Z",
        ] {
            assert_eq!(when(bad, nine), None, "{bad}");
        }
    }
}
