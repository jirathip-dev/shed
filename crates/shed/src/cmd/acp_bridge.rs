use anyhow::Context as _;
use shed_server::lane;
use shed_server::runner::ExitCode;

use crate::attach::RawMode;
use crate::cx::{Cx, On};

pub const ON: On = On::No;

#[derive(clap::Args)]
#[command(hide = true)]
pub struct Args {
    #[arg(last = true, required = true)]
    cmd: Vec<String>,
}

pub fn run(_: &Cx<'_>, Args { cmd }: Args) -> anyhow::Result<ExitCode> {
    let here = shed_server::host::cwd().context("current directory")?;
    let _raw = RawMode::enter(1, 0)?;
    let code = lane::bridge(&cmd, &here)?;
    Ok(ExitCode::from(u8::try_from(code).unwrap_or(1)))
}
