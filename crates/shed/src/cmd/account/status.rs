use shed_host::proto::{Account, AccountName, Method};
use shed_host::runner::ExitCode;

use crate::cx::Cx;

#[derive(clap::Args)]
pub struct Args {
    provider: String,
    name: String,
}

pub fn run(cx: &Cx<'_>, args: Args) -> anyhow::Result<ExitCode> {
    let mut shed = cx.server.connect(None)?;
    let named = AccountName {
        provider: args.provider,
        name: args.name,
        file_at: None,
        machine: cx.server.machine(),
    };
    let account: Account = shed.call(Method::AccountStatus, &named)?;
    crate::account::shown(cx, &account)
}
