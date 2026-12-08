use serde_json::json;
use shed_client::Calls as _;
use shed_server::runner::ExitCode;

use crate::cx::{Cx, On};

pub const ON: On = On::Link;

#[derive(clap::Args)]
pub struct Args {
    name: String,
    mode: String,
}

pub fn run(cx: &Cx<'_>, args: Args) -> anyhow::Result<ExitCode> {
    let name = cx.server.name(args.name);
    cx.server.connect(None)?.mode(&name, &args.mode)?;
    cx.print(&json!({}), String::new)?;
    Ok(ExitCode::SUCCESS)
}
