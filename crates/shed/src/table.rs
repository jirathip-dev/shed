use std::fmt::Write as _;

use shed_host::proto::TerminalInfo;
use shed_host::proto::flow::Life;

pub fn totals(list: &[TerminalInfo]) -> String {
    let (mut awake, mut asleep, mut agent, mut work) = (0, 0, 0, 0);
    for t in list.iter().filter(|t| t.live()) {
        if state_word(t) == "hibernated" {
            asleep += 1;
        } else {
            awake += 1;
        }
        if let Some(r) = t.resources {
            agent += r.agent_mb.unwrap_or(0);
            work += r.work_mb.unwrap_or(r.rss_mb);
        }
    }
    format!("{awake} awake, {asleep} hibernated; agent {agent}M, work {work}M\n")
}

fn preparing(t: &TerminalInfo) -> Option<&str> {
    let note = t.reported.as_ref()?.note.as_deref();
    note.filter(|_| t.flow.state == Life::Starting && t.pid.is_none())
}

pub fn state_word(t: &TerminalInfo) -> &str {
    if preparing(t).is_some() {
        return "starting";
    }
    match (t.live(), &t.reported) {
        (true, Some(r)) if t.acp.is_some() => &r.state,
        (true, _) => "running",
        (false, _) => "exited",
    }
}

pub fn table(list: &[TerminalInfo], top: bool) -> String {
    let dash = |v: Option<String>| v.unwrap_or_else(|| "-".to_owned());
    let mb = |v: Option<u64>| dash(v.map(|v| format!("{v}M")));
    let head = if top {
        "NAME STATE EXIT PID AGENT WORK CPU TOKENS CACHE CACHE-LIKELY LIMIT LABELS CMD"
    } else {
        "NAME STATE EXIT PID RSS CPU TOK/S LABELS CMD"
    };
    let mut rows = vec![head.split(' ').map(str::to_owned).collect::<Vec<_>>()];
    for t in list {
        let labels: Vec<String> = t.labels.iter().map(|(k, v)| format!("{k}={v}")).collect();
        let usage = t.session.as_ref().and_then(|s| s.usage.as_ref());
        let r = t.resources;
        let mut row = vec![
            t.name.clone(),
            state_word(t).to_owned(),
            dash(t.exit.map(|v| v.to_string())),
            dash(t.pid.map(|v| v.to_string())),
        ];
        if top {
            row.push(mb(r.and_then(|r| r.agent_mb)));
            row.push(mb(r.map(|r| r.work_mb.unwrap_or(r.rss_mb))));
        } else {
            row.push(mb(r.map(|r| r.rss_mb)));
        }
        row.push(dash(r.map(|r| format!("{}%", r.cpu_pct))));
        if top {
            let window = usage.and_then(|u| u.used.zip(u.size));
            row.push(dash(window.map(|(used, size)| {
                format!("{}k/{}k", used / 1000, size / 1000)
            })));
            let cache = usage.and_then(|u| u.turn?.cache_share());
            row.push(dash(cache.map(|p| format!("{p}%"))));
            row.push(dash(
                t.session.as_ref().and_then(|s| s.cache_likely.clone()),
            ));
            row.push(mb(t.mem_max_mb));
        } else {
            let stats = t.session.as_ref().and_then(|s| s.stats);
            row.push(dash(
                stats
                    .and_then(|s| s.total.output_rate)
                    .map(|r| r.to_string()),
            ));
        }
        row.push(if labels.is_empty() {
            "-".to_owned()
        } else {
            labels.join(",")
        });
        row.push(preparing(t).map_or_else(|| t.cmd.join(" "), |note| format!("({note})")));
        rows.push(row);
    }
    columns(&rows)
}

pub fn exited(t: &TerminalInfo) -> String {
    let code = t.exit.map(|code| format!(" {code}")).unwrap_or_default();
    format!("{} exited{code}\n", t.name)
}

pub fn columns(rows: &[Vec<String>]) -> String {
    let mut widths = vec![0; rows.first().map_or(0, Vec::len)];
    for row in rows {
        for (w, cell) in widths.iter_mut().zip(row) {
            *w = cell.chars().count().max(*w);
        }
    }
    let mut out = String::new();
    for row in rows {
        let cells: Vec<String> = row
            .iter()
            .zip(&widths)
            .map(|(c, w)| format!("{c:<w$}"))
            .collect();
        writeln!(out, "{}", cells.join("  ").trim_end()).ok();
    }
    out
}
