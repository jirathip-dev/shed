use shed_host::runner::ExitCode;

use crate::cx::{Cx, On};
use crate::out;

pub const ON: On = On::No;

#[derive(clap::Args)]
pub struct Args {}

pub fn run(_: &Cx<'_>, _: Args) -> ExitCode {
    out::line(format_args!("{:#}", shed_host::proto::openrpc()));
    ExitCode::SUCCESS
}
