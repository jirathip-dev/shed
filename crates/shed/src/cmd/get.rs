use shed_client::Calls as _;

use crate::cx::{Cx, On};

pub const ON: On = On::Link;

pub use crate::args::Terminal as Args;

pub fn run(cx: &Cx<'_>, args: Args) -> anyhow::Result<()> {
    let info = cx.server.connect(None)?.get(&cx.server.name(args.name))?;
    let pretty = serde_json::to_string_pretty(&info)?;
    cx.print(&info, || format!("{pretty}\n"))
}
