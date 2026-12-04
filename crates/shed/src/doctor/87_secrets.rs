use shed_server::proto::CheckStatus;

use crate::service::{Checks, Row};

pub(super) fn rows(cx: &Checks<'_>) -> Vec<Row> {
    let problems = shed_server::secrets::problems(&cx.paths.state).into_iter();
    let row = |(fails, text)| Row {
        mark: if fails { CheckStatus::Fail } else { CheckStatus::Warn },
        what: "secrets",
        text,
    };
    problems.map(row).collect()
}
