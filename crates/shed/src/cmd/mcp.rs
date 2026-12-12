use clap::Subcommand;
use shed_client::Calls as _;
use shed_server::runner::ExitCode;

use crate::cx::{Cx, On};

pub const ON: On = On::No;

#[derive(clap::Args)]
#[command(hide = true)]
pub struct Args {
    #[command(subcommand)]
    action: Action,
}

#[derive(Subcommand)]
enum Action {
    Proxy { terminal: String, server: String },
}

pub fn run(cx: &Cx<'_>, args: Args) -> anyhow::Result<ExitCode> {
    let Action::Proxy { terminal, server } = args.action;
    let server = cx.server.connect(Some(false))?.tools_proxy(&terminal, &server)?;
    shed_server::tools::proxy::run(server).map_err(anyhow::Error::msg)?;
    Ok(ExitCode::SUCCESS)
}
