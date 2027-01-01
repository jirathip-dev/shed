use crate::cx::{Cx, On};

include!("../../generated/account.rs");

pub const ON: On = On::Link;

#[derive(clap::Args)]
pub struct Args {
    #[command(subcommand)]
    action: Action,
}

pub fn run(cx: &Cx<'_>, args: Args) -> anyhow::Result<()> {
    act(cx, args.action)
}
