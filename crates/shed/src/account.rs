use std::fmt::Write as _;

use shed_server::proto::Account;
use shed_server::runner::ExitCode;

use crate::cx::Cx;

pub fn table(list: &[Account]) -> String {
    let mut out = String::from("ACCOUNT  STATE  WHO  USAGE  TOKEN  LINE\n");
    for a in list {
        let usage = a.usage.iter().flat_map(|u| &u.windows);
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
        let state = format!("{:?}{ends}", a.state).to_lowercase();
        let who = a.who.as_deref().unwrap_or("-");
        let preferred = if a.preferred { " (preferred)" } else { "" };
        let account = format!("{}/{}{preferred}", a.provider, a.name);
        let usage = usage.join(",");
        writeln!(
            out,
            "{account}  {state}  {who}  {usage}  {token}  {}",
            a.line
        )
        .ok();
    }
    out
}

pub fn shown(cx: &Cx<'_>, account: &Account) -> anyhow::Result<ExitCode> {
    cx.print(account, || table(std::slice::from_ref(account)))?;
    Ok(ExitCode::SUCCESS)
}

#[cfg(test)]
fn listed(ends: serde_json::Value) -> String {
    let mut a =
        serde_json::json!({"provider": "fake", "name": "work", "state": "ready", "line": "in"});
    a["ends"] = ends;
    table(&[serde_json::from_value(a).expect("an account")])
}

#[test]
fn ls_shows_the_end_date_and_ending_then_ended() {
    let row = |phase| listed(serde_json::json!({"on": "2027-01-01", "phase": phase}));
    let rows = ["ends", "ending", "ended"].map(row);
    let rows = rows.iter().map(|t| t.lines().nth(1).unwrap_or_default());
    assert_eq!(
        rows.collect::<Vec<_>>(),
        [
            "fake/work  ready (ends 2027-01-01)  -    -  in",
            "fake/work  ready (ending 2027-01-01)  -    -  in",
            "fake/work  ready (ended 2027-01-01)  -    -  in",
        ]
    );
    assert!(listed(serde_json::Value::Null).contains("fake/work  ready  -"));
}
