use std::fmt::Write as _;

use shed_host::proto::flow::account::State;
use shed_host::proto::{Account, AccountName, AuthError, stamp};

use crate::cx::Cx;
use crate::out::age;

#[derive(clap::Args)]
pub struct Named {
    provider: String,
    name: String,
}

impl Named {
    pub fn on(self, cx: &Cx<'_>) -> AccountName {
        AccountName {
            provider: self.provider,
            name: self.name,
            file_at: None,
            machine: cx.server.machine(),
        }
    }
}

pub fn table(list: &[Account], now: u64) -> String {
    let ago = |at: u64| format!("{} ago", age(now.saturating_sub(at)));
    let mut out = String::from("ACCOUNT  STATE  CHECKED  WHO  USAGE  TOKEN  LINE\n");
    for a in list {
        let usage = a.usage.iter().flat_map(|u| &u.windows);
        let usage = usage.filter(|w| w.resets_at.is_none_or(|t| t > now));
        let usage = usage.map(|w| format!("{} {}%", w.id, w.used_pct));
        let balance = a
            .balance
            .iter()
            .map(|b| format!("{} {}", b.total, b.currency));
        let usage: Vec<_> = usage.chain(balance).collect();
        let token = a.token.map_or("-".to_owned(), |t| match t.expires_at {
            Some(at) => format!("until {at}"),
            None => "saved".to_owned(),
        });
        let ends =
            (a.ends.as_ref()).map_or(String::new(), |e| format!(" ({:?} {})", e.phase, e.on));
        let base = if a.drifted() {
            "drifted"
        } else {
            match a.flow.as_ref().map(|f| f.state) {
                Some(State::SignedIn) => "signed_in",
                Some(State::AtLimit) => "at_limit",
                Some(State::Switched) => "switched",
                Some(State::SignedOut) => "signed_out",
                None => "-",
            }
        };
        let state = format!("{base}{ends}").to_lowercase();
        let who = a.who.as_deref().unwrap_or("-");
        let preferred = if a.preferred { " (preferred)" } else { "" };
        let account = format!("{}/{}{preferred}", a.provider, a.name);
        let checked = a.checked_at.map_or("-".to_owned(), ago);
        let usage = match usage.join(",") {
            none if none.is_empty() => "-".to_owned(),
            usage => usage,
        };
        let line = match AuthError::read(&a.line) {
            Some(e) => {
                let (at, ago) = (stamp(e.at), ago(e.at));
                format!("auth required (session {}, {at}, {ago})", e.session)
            }
            None => a.line.clone(),
        };
        writeln!(
            out,
            "{account}  {state}  {checked}  {who}  {usage}  {token}  {line}"
        )
        .ok();
    }
    out
}

pub fn shown(cx: &Cx<'_>, account: &Account) -> anyhow::Result<()> {
    let now = shed_host::clock::unix_now();
    cx.print(account, || table(std::slice::from_ref(account), now))
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use super::table;

    const NOW: u64 = 1_798_185_548;

    fn row(fields: &Value) -> String {
        let mut a = json!({
            "provider": "fake",
            "name": "work",
            "flow": {"state": "signed_in", "since": 0, "row": "A1"},
            "line": "in",
        });
        let fields = fields.as_object().expect("an object").clone();
        a.as_object_mut().expect("an object").extend(fields);
        let table = table(&[serde_json::from_value(a).expect("an account")], NOW);
        table.lines().nth(1).unwrap_or_default().to_owned()
    }

    #[test]
    fn ls_shows_the_end_date_and_ending_then_ended() {
        for phase in ["ends", "ending", "ended"] {
            assert_eq!(
                row(&json!({"ends": {"on": "2027-01-01", "phase": phase}})),
                format!("fake/work  signed_in ({phase} 2027-01-01)  -  -  -  -  in")
            );
        }
        assert_eq!(row(&json!({})), "fake/work  signed_in  -  -  -  -  in");
    }

    #[test]
    fn bug_930_ls_shows_how_long_ago_each_account_was_checked() {
        for (secs, age) in [(0, "0s"), (125, "2m"), (10_800, "3h"), (777_600, "9d")] {
            let shown = row(&json!({"checked_at": NOW - secs}));
            assert_eq!(
                shown,
                format!("fake/work  signed_in  {age} ago  -  -  -  in")
            );
        }
        let ahead = row(&json!({"checked_at": NOW + 5}));
        assert!(ahead.contains("  0s ago  "), "{ahead}");
    }

    #[test]
    fn bug_930_ls_shows_no_window_past_its_reset_and_keeps_one_without_a_reset_and_a_balance() {
        let window = |id: &str, resets_at: Option<u64>| json!({"id": id, "used_pct": 40, "resets_at": resets_at});
        let usage = |windows: &[Value]| json!({"windows": windows, "read_at": 1});
        let (past, now) = (window("5h", Some(NOW - 1)), window("7d", Some(NOW)));
        let gone = usage(&[past.clone(), now.clone()]);
        assert_eq!(
            row(&json!({"usage": gone})),
            "fake/work  signed_in  -  -  -  -  in"
        );
        let held = [past, now, window("30d", Some(NOW + 1)), window("1y", None)];
        let balance = json!({"currency": "CNY", "total": 4.5, "read_at": 1});
        assert_eq!(
            row(&json!({"usage": usage(&held), "balance": balance})),
            "fake/work  signed_in  -  -  30d 40%,1y 40%,4.5 CNY  -  in"
        );
        assert_eq!(
            row(&json!({"usage": gone, "balance": balance})),
            "fake/work  signed_in  -  -  4.5 CNY  -  in"
        );
    }

    #[test]
    fn bug_930_ls_shows_a_login_error_s_time_and_age() {
        let out = json!({
            "flow": {"state": "signed_out", "since": 0, "row": "A2"},
            "line": "auth required (session s, at 1798181948)",
        });
        assert_eq!(
            row(&out),
            "fake/work  signed_out  -  -  -  -  auth required (session s, 2026-12-25 06:59 UTC, 1h ago)"
        );
    }

    #[test]
    fn ls_says_drifted_only_of_an_account_that_needs_a_login() {
        let state = |state: &str| {
            let flow = json!({"state": state, "since": 0, "row": "A1"});
            row(&json!({"drift": "drifted", "flow": flow}))
        };
        assert!(state("signed_in").starts_with("fake/work  signed_in  "));
        assert!(state("at_limit").starts_with("fake/work  at_limit  "));
        assert!(state("signed_out").starts_with("fake/work  drifted  "));
    }
}
