use shed_host::proto::{AccountName, Method};
use shed_host::runner::ExitCode;

use crate::cx::Cx;
use crate::out;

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
    let _: serde_json::Value = shed.call(Method::AccountRm, &named)?;
    out::line(format_args!("{}/{} removed", named.provider, named.name));
    Ok(ExitCode::SUCCESS)
}
