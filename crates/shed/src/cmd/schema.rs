use crate::cx::{Cx, On};
use crate::out;

pub const ON: On = On::No;

#[derive(clap::Args)]
pub struct Args {}

pub fn run(_: &Cx<'_>, _: Args) -> anyhow::Result<()> {
    let schema = shed_host::proto::openrpc();
    out::print(false, &schema, || format!("{schema:#}\n"))
}
