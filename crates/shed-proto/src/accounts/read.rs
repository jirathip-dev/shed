use serde_json::Value;

use crate::{Balance, Provider, Status, Usage, Window, WindowRead};

pub(super) const DAY: u64 = 86_400;

const MONTHS: [&str; 12] = [
    "jan", "feb", "mar", "apr", "may", "jun", "jul", "aug", "sep", "oct", "nov", "dec",
];

fn one_line(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

impl Provider {
    /// What the status command said, by its exit, its stdout and its stderr.
    #[must_use]
    pub fn read_status(&self, ok: bool, stdout: &str, stderr: &str) -> Status {
        let out = if stdout.trim().is_empty() {
            stderr
        } else {
            stdout
        };
        let plain = || Status {
            signed_in: ok,
            line: one_line(out),
            who: None,
        };
        let Some(read) = &self.status_read else {
            return plain();
        };
        let Ok(Value::Object(v)) = serde_json::from_str(stdout) else {
            return plain();
        };
        let text = |k: &str| v.get(k).and_then(Value::as_str);
        let who = read.who.iter().find_map(|k| text(k));
        let how = read.how.as_deref().and_then(text);
        let signed_in = v.get(&read.signed_in).and_then(Value::as_bool);
        let line = match (signed_in, how, who) {
            (Some(true), Some(how), Some(who)) => format!("signed in · {how} ({who})"),
            (Some(true), Some(how), None) => format!("signed in · {how}"),
            (Some(true), None, _) => "signed in".to_owned(),
            (Some(false), ..) => "signed out".to_owned(),
            (None, ..) => "status unknown".to_owned(),
        };
        Status {
            signed_in: signed_in.unwrap_or(ok),
            line: one_line(&line),
            who: who.map(one_line),
        }
    }

    /// The usage probe's reading at `now`; none without a probe or when no window reads.
    #[must_use]
    pub fn read_usage(&self, stdout: &str, now: u64) -> Option<Usage> {
        let probe = self.usage.as_ref()?;
        let window = |w: &WindowRead| {
            let rest = (stdout.lines()).find_map(|l| l.trim().strip_prefix(w.line.as_str()))?;
            let (used, after) = rest.split_once(w.used.as_str())?;
            let resets = after.split_once(w.resets.as_str());
            Some(Window {
                id: w.id.clone(),
                used_pct: used.split_whitespace().last()?.parse().ok()?,
                resets_at: resets.and_then(|(_, at)| when(at, now)),
            })
        };
        let windows: Vec<_> = probe.windows.iter().filter_map(window).collect();
        let extra =
            (probe.extra.as_deref()).map(|e| stdout.lines().any(|l| l.trim().starts_with(e)));
        (!windows.is_empty()).then_some(Usage {
            windows,
            read_at: now,
            extra,
        })
    }

    /// The balance probe's reading of the API's answer `body` at `now`; none without a probe or when it does
    /// not read.
    #[must_use]
    pub fn read_balance(&self, body: &str, now: u64) -> Option<Balance> {
        let probe = self.balance.as_ref()?;
        let answer: Value = serde_json::from_str(body).ok()?;
        let at = |path: &[Value]| {
            path.iter().try_fold(&answer, |v, step| match step {
                Value::String(key) => v.get(key),
                Value::Number(i) => v.get(usize::try_from(i.as_u64()?).ok()?),
                _ => None,
            })
        };
        let total = match at(&probe.total)? {
            Value::String(text) => text.trim().parse().ok()?,
            number => number.as_f64()?,
        };
        Some(Balance {
            currency: at(&probe.currency)?.as_str()?.to_owned(),
            total,
            read_at: now,
        })
    }
}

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

pub(super) fn iso(text: &str) -> Option<u64> {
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

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use serde_json::Value;

    use super::{DAY, civil_days, when};
    use crate::{BalanceProbe, EndPhase, Provider, UsageProbe, WindowRead, day_start};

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

    fn probe() -> Provider {
        let window = |id: &str, line: &str| WindowRead {
            id: id.to_owned(),
            line: line.to_owned(),
            used: "% used".to_owned(),
            resets: "resets".to_owned(),
        };
        let usage = UsageProbe {
            command: "usage".to_owned(),
            env: BTreeMap::new(),
            unset: Vec::new(),
            fresh: 60,
            hold: 60,
            windows: vec![window("5h", "Session:"), window("7d", "Week:")],
            extra: Some("Extra usage on".to_owned()),
        };
        let balance = BalanceProbe {
            url: "https://balance.test".to_owned(),
            auth: "bearer".to_owned(),
            currency: vec![Value::from("data"), Value::from(0), Value::from("cur")],
            total: vec![Value::from("data"), Value::from(0), Value::from("total")],
            fresh: 60,
        };
        Provider {
            usage: Some(usage),
            balance: Some(Box::new(balance)),
            ..Provider::default()
        }
    }

    #[test]
    fn a_probe_reads_its_windows_and_its_balance() {
        let p = probe();
        let out = "  Session: 42% used, resets in 1h\nWeek: 7% used\n Extra usage on\n";
        let usage = p.read_usage(out, 1_000).unwrap();
        let read: Vec<_> = (usage.windows.iter())
            .map(|w| (w.id.as_str(), w.used_pct, w.resets_at))
            .collect();
        assert_eq!(read, [("5h", 42, Some(4_600)), ("7d", 7, None)]);
        assert_eq!((usage.read_at, usage.extra), (1_000, Some(true)));
        assert_eq!(p.read_usage("nothing here", 1_000), None);
        let body = r#"{"data":[{"cur":"USD","total":"12.5"}]}"#;
        let balance = p.read_balance(body, 7).unwrap();
        assert_eq!(
            (balance.currency.as_str(), balance.total, balance.read_at),
            ("USD", 12.5, 7)
        );
        let number = r#"{"data":[{"cur":"EUR","total":3}]}"#;
        assert_eq!(p.read_balance(number, 7).map(|b| b.total), Some(3.0));
        assert_eq!(p.read_balance(r#"{"data":{}}"#, 7), None);
    }

    #[test]
    fn a_plain_status_is_one_line() {
        let status = Provider::default().read_status(true, "", "  signed\n   in  as  me \n");
        assert_eq!(
            (status.signed_in, status.line.as_str()),
            (true, "signed in as me")
        );
    }
}
