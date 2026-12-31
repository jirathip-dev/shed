use serde_json::Value;
use shed_proto_accounts::{Balance, Status, Usage, Window, WindowRead, when};

use crate::Provider;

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
        let total: f64 = match at(&probe.total)? {
            Value::String(text) => text.trim().parse().ok()?,
            number => number.as_f64()?,
        };
        Some(Balance {
            currency: at(&probe.currency)?.as_str()?.to_owned(),
            total: Some(total).filter(|t| t.is_finite())?,
            read_at: now,
        })
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use serde_json::Value;
    use shed_proto_accounts::{BalanceProbe, UsageProbe, WindowRead};

    use crate::Provider;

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
        for total in ["NaN", "inf", "-infinity", "1e999"] {
            let body = format!(r#"{{"data":[{{"cur":"USD","total":"{total}"}}]}}"#);
            assert_eq!(p.read_balance(&body, 7), None, "{total}");
        }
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
