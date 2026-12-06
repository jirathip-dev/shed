use shed_server::runner::ExitCode;

use crate::cx::{Cx, On};

include!(concat!(env!("OUT_DIR"), "/account.rs"));

pub const ON: On = On::Link;

#[derive(clap::Args)]
pub struct Args {
    #[command(subcommand)]
    action: Action,
}

pub fn run(cx: &Cx<'_>, args: Args) -> anyhow::Result<ExitCode> {
    act(cx, args.action)
}
