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
    use super::{DAY, civil_days, iso, stamp, when};
    use crate::{EndPhase, day_start};

    fn day(y: u64, m: u64, d: u64) -> u64 {
        civil_days(y, m, d).unwrap_or(u64::MAX) * DAY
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
