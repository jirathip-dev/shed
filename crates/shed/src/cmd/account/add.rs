use std::path::PathBuf;

use shed_client::Calls as _;
use shed_server::proto::AccountAdd;
use shed_server::runner::ExitCode;

use crate::cx::Cx;

#[derive(clap::Args)]
pub struct Args {
    provider: String,
    name: String,
    #[arg(long, value_name = "DIR")]
    folder: Option<PathBuf>,
    #[arg(long, value_name = "FILE")]
    token_file: Option<PathBuf>,
}

pub fn run(cx: &Cx<'_>, args: Args) -> anyhow::Result<ExitCode> {
    let shed = cx.server.connect(None)?;
    let folder = args.folder.map(|f| cx.server.resolve(f)).transpose()?;
    let token_file = args.token_file.map(|f| cx.server.resolve(f)).transpose()?;
    let add = AccountAdd {
        provider: args.provider,
        name: args.name,
        folder,
        token_file,
        machine: cx.server.machine(),
    };
    crate::account::shown(cx, &shed.account_add(&add)?)
}
