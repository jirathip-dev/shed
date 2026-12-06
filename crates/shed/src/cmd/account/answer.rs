use shed_client::Calls as _;
use shed_server::proto::AccountAnswer;
use shed_server::runner::ExitCode;

use crate::cx::Cx;

#[derive(clap::Args)]
pub struct Args {
    provider: String,
    name: String,
    answer: String,
}

pub fn run(cx: &Cx<'_>, args: Args) -> anyhow::Result<ExitCode> {
    let shed = cx.server.connect(None)?;
    shed.account_answer(&AccountAnswer {
        provider: args.provider,
        name: args.name,
        answer: args.answer,
        machine: cx.server.machine(),
    })?;
    Ok(ExitCode::SUCCESS)
}
