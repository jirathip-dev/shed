use anyhow::Context as _;

use crate::attach::RawMode;
use crate::cx::{Cx, On, exit};

pub const ON: On = On::No;

#[derive(clap::Args)]
#[command(hide = true)]
pub struct Args {
    #[arg(last = true, required = true)]
    cmd: Vec<String>,
}

pub fn run(_: &Cx<'_>, Args { cmd }: Args) -> anyhow::Result<()> {
    let here = shed_host::host::cwd().context("current directory")?;
    let _raw = RawMode::enter(1, 0)?;
    exit(shed_lane::bridge(&cmd, &here)?)
}
