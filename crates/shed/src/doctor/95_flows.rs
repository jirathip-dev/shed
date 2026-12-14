use shed_client::Calls as _;
use shed_server::proto::{Report, ReportParams};

use shed_server::proto::CheckStatus;

use crate::service::{Checks, Row};

pub(super) fn rows(cx: &Checks<'_>) -> Vec<Row> {
    let since = Some(shed_server::clock::unix_now().saturating_sub(86_400));
    let params = ReportParams { since, machine: None };
    let report = cx.server.as_ref().map(|c| c.flow_report(&params));
    let count = |r: Report| -> u64 {
        r.flows
            .into_iter()
            .map(|f| f.stuck.values().sum::<u64>() + f.unexpected.values().sum::<u64>())
            .sum()
    };
    let lines = report.map(|r| r.map(count));
    let (mark, text) = match lines {
        Ok(Ok(0)) => (CheckStatus::Ok, "no stuck or unexpected flow rows".to_owned()),
        Ok(Ok(1)) => (
            CheckStatus::Warn,
            "1 stuck or unexpected flow row; see shed flow report".to_owned(),
        ),
        Ok(Ok(n)) => (
            CheckStatus::Warn,
            format!("{n} stuck or unexpected flow rows; see shed flow report"),
        ),
        Ok(Err(e)) => (CheckStatus::Warn, e.to_string()),
        Err(_) => (CheckStatus::Warn, "no server to ask".to_owned()),
    };
    vec![Row { mark, what: "flows", text }]
}
