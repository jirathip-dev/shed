use std::fmt::Write as _;

use shed_server::proto::CheckStatus;
use shed_server::runner::ExitCode;

use crate::cx::{Cx, On};
use crate::service;

pub const ON: On = On::No;

#[derive(clap::Args)]
pub struct Args {}

pub fn run(cx: &Cx<'_>, _: Args) -> anyhow::Result<ExitCode> {
    let checks = service::doctor(cx.paths)?;
    cx.print(&checks, || {
        let mut text = String::new();
        for c in &checks {
            let mark = match c.status {
                CheckStatus::Ok => "ok",
                CheckStatus::Fail => "FAIL",
                CheckStatus::Warn => "--",
            };
            writeln!(text, "{mark:<5} {:<8} {}", c.check, c.detail).ok();
        }
        text
    })?;
    let ok = checks.iter().all(|c| c.status != CheckStatus::Fail);
    Ok(if ok {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    })
}
