const DAY: i64 = 86_400;

/// How a time was written: its zone and the digits of its fraction.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Form {
    zone: Zone,
    fraction: usize,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
enum Zone {
    #[default]
    Utc,
    Unnamed,
    Offset(i64),
}

/// Reads `text` as unix seconds and the form it was written in; a time with no zone is UTC.
#[must_use]
pub fn parse(text: &str) -> Option<(u64, Form)> {
    let (date, rest) = text.trim().split_once(['T', 't', ' '])?;
    let [year, month, day] = numbers(date, '-')?;
    let end = rest.find(['Z', 'z', '+', '-']).unwrap_or(rest.len());
    let (time, zone) = rest.split_at_checked(end)?;
    let zone = zone_of(zone)?;
    let (whole, fraction) = time.split_once('.').unwrap_or((time, ""));
    let [hour, min, sec] = numbers(whole, ':')?;
    let real = (1..=12).contains(&month)
        && (1..=31).contains(&day)
        && (0..24).contains(&hour)
        && (0..60).contains(&min)
        && (0..=60).contains(&sec)
        && fraction.bytes().all(|b| b.is_ascii_digit());
    if !real {
        return None;
    }
    let ahead = match zone {
        Zone::Offset(secs) => secs,
        Zone::Utc | Zone::Unnamed => 0,
    };
    let secs = days(year, month, day)? * DAY + hour * 3600 + min * 60 + sec - ahead;
    let form = Form {
        zone,
        fraction: fraction.len(),
    };
    Some((u64::try_from(secs).ok()?, form))
}

/// Writes `secs` in UTC, as `2026-01-31T08:00:00Z`.
#[must_use]
pub fn utc(secs: u64) -> String {
    Form::default().write(secs)
}

impl Form {
    /// Writes `secs` in this form.
    #[must_use]
    pub fn write(&self, secs: u64) -> String {
        let (ahead, zone) = match self.zone {
            Zone::Utc => (0, "Z".to_owned()),
            Zone::Unnamed => (0, String::new()),
            Zone::Offset(by) => {
                let sign = if by < 0 { '-' } else { '+' };
                let mins = by.abs() / 60;
                (by, format!("{sign}{:02}:{:02}", mins / 60, mins % 60))
            }
        };
        let local = i64::try_from(secs).unwrap_or(i64::MAX - DAY) + ahead;
        let (year, month, day) = date(local.div_euclid(DAY));
        let rem = local.rem_euclid(DAY);
        let (hour, min, sec) = (rem / 3600, rem % 3600 / 60, rem % 60);
        let fraction = match self.fraction {
            0 => String::new(),
            digits => format!(".{}", "0".repeat(digits)),
        };
        format!("{year:04}-{month:02}-{day:02}T{hour:02}:{min:02}:{sec:02}{fraction}{zone}")
    }
}

fn numbers(text: &str, by: char) -> Option<[i64; 3]> {
    let mut parts = text.split(by).map(|p| {
        let digits = !p.is_empty() && p.len() <= 4 && p.bytes().all(|b| b.is_ascii_digit());
        digits.then(|| p.parse::<i64>().ok()).flatten()
    });
    let three = [parts.next()??, parts.next()??, parts.next()??];
    parts.next().is_none().then_some(three)
}

fn zone_of(text: &str) -> Option<Zone> {
    let by = match text {
        "" => return Some(Zone::Unnamed),
        "Z" | "z" => return Some(Zone::Utc),
        _ => text.get(1..)?.replace(':', ""),
    };
    if by.len() != 4 {
        return None;
    }
    let hours: i64 = by.get(..2)?.parse().ok()?;
    let mins: i64 = by.get(2..)?.parse().ok()?;
    let secs = hours * 3600 + mins * 60;
    let west = text.starts_with('-');
    (hours < 24 && mins < 60).then_some(Zone::Offset(if west { -secs } else { secs }))
}

fn days(year: i64, month: i64, day: i64) -> Option<i64> {
    let y = year - i64::from(month <= 2);
    let of_era = y.rem_euclid(400);
    let of_year = (153 * ((month + 9) % 12) + 2) / 5 + day - 1;
    let total = y.div_euclid(400) * 146_097 + of_era * 365 + of_era / 4 - of_era / 100 + of_year;
    (total >= 719_468).then_some(total - 719_468)
}

fn date(days: i64) -> (i64, i64, i64) {
    let z = days + 719_468;
    let of_era = z.rem_euclid(146_097);
    let yoe = (of_era - of_era / 1460 + of_era / 36_524 - of_era / 146_096) / 365;
    let of_year = of_era - (365 * yoe + yoe / 4 - yoe / 100);
    let shifted = (5 * of_year + 2) / 153;
    let month = (shifted + 2) % 12 + 1;
    let year = yoe + z.div_euclid(146_097) * 400 + i64::from(month <= 2);
    (year, month, of_year - (153 * shifted + 2) / 5 + 1)
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::{parse, utc};

    #[test]
    fn a_zone_moves_the_time_it_names() {
        let noon = 1_767_268_800;
        for (text, secs) in [
            ("2026-01-01T12:00:00Z", noon),
            ("2026-01-01T12:00:00", noon),
            ("2026-01-01T19:00:00+07:00", noon),
            ("2026-01-01T04:30:00.250-0730", noon),
            ("1970-01-01T00:00:00Z", 0),
            ("2000-02-29T00:00:00Z", 951_782_400),
            ("2026-12-14T09:12:03Z", 1_797_239_523),
            ("2024-02-29T00:00:00Z", 1_709_164_800),
        ] {
            assert_eq!(parse(text).map(|p| p.0), Some(secs), "{text}");
        }
        for text in [
            "",
            "soon",
            "2026-01-01",
            "2026-13-01T00:00:00Z",
            "2026-01-01T00:00:00+7",
        ] {
            assert_eq!(parse(text), None, "{text}");
        }
    }

    #[test]
    fn a_time_is_written_in_the_form_it_was_read_in() {
        for (text, later) in [
            ("2020-01-01T00:00:00Z", "2026-01-01T12:00:00Z"),
            ("2020-01-01T00:00:00", "2026-01-01T12:00:00"),
            ("2020-01-01T00:00:00.123456", "2026-01-01T12:00:00.000000"),
            ("2020-01-01T00:00:00+07:00", "2026-01-01T19:00:00+07:00"),
            ("2020-01-01T00:00:00-07:30", "2026-01-01T04:30:00-07:30"),
        ] {
            let (_, form) = parse(text).expect(text);
            assert_eq!(form.write(1_767_268_800), later);
        }
    }

    proptest! {
        #[test]
        fn a_written_time_reads_back_as_itself(secs in 0u64..250_000_000_000) {
            prop_assert_eq!(parse(&utc(secs)).map(|p| p.0), Some(secs));
        }
    }
}
