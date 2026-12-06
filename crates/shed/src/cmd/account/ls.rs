use shed_server::proto::{Account, AccountsParams, Method};
use shed_server::runner::ExitCode;

use crate::cx::Cx;

#[derive(clap::Args)]
pub struct Args {
    provider: Option<String>,
}

pub fn run(cx: &Cx<'_>, args: Args) -> anyhow::Result<ExitCode> {
    let mut shed = cx.server.connect(None)?;
    let params = AccountsParams {
        provider: args.provider,
        machine: cx.server.machine(),
    };
    let list: Vec<Account> = shed.call(Method::AccountLs, &params)?;
    cx.print(&list, || crate::account::table(&list))?;
    Ok(ExitCode::SUCCESS)
}
