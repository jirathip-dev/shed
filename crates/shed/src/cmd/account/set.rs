use shed_client::Calls as _;
use shed_server::proto::AccountSet;
use shed_server::runner::ExitCode;

use crate::cx::Cx;

#[derive(clap::Args)]
pub struct Args {
    provider: String,
    name: String,
    #[arg(
        long,
        value_name = "YYYY-MM-DD",
        required_unless_present = "clear_ends"
    )]
    ends: Option<String>,
    #[arg(long, conflicts_with = "ends")]
    clear_ends: bool,
}

pub fn run(cx: &Cx<'_>, args: Args) -> anyhow::Result<ExitCode> {
    let shed = cx.server.connect(None)?;
    let set = AccountSet {
        provider: args.provider,
        name: args.name,
        ends: args.ends,
        machine: cx.server.machine(),
    };
    crate::account::shown(cx, &shed.account_set(&set)?)
}
