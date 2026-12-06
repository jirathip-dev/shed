use std::fmt::Write as _;

use shed_server::proto::{AccountMoves, AccountUse, Method};
use shed_server::runner::ExitCode;

use crate::cx::Cx;

#[derive(clap::Args)]
pub struct Args {
    provider: String,
    #[arg(required_unless_present = "clear", conflicts_with = "clear")]
    name: Option<String>,
    #[arg(long)]
    clear: bool,
}

pub fn run(cx: &Cx<'_>, args: Args) -> anyhow::Result<ExitCode> {
    let mut shed = cx.server.connect(None)?;
    let params = AccountUse {
        provider: args.provider,
        name: args.name,
        machine: cx.server.machine(),
    };
    let moves: AccountMoves = shed.call(Method::AccountUse, &params)?;
    cx.print(&moves, || {
        let mut out = String::new();
        for t in &moves.moved {
            writeln!(out, "{t}  moved").ok();
        }
        for s in &moves.stayed {
            writeln!(out, "{}  stayed: {}", s.terminal, s.why).ok();
        }
        out
    })?;
    Ok(ExitCode::SUCCESS)
}
