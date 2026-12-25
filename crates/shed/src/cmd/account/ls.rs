use shed_host::proto::{Account, AccountsParams, Method};
use shed_host::runner::ExitCode;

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
    let now = shed_host::clock::unix_now();
    cx.print(&list, || crate::account::table(&list, now))?;
    Ok(ExitCode::SUCCESS)
}
