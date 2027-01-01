use shed_client::Calls as _;

use crate::cx::{Cx, On};
use crate::table::exited;

pub const ON: On = On::Link;

pub use crate::args::Terminal as Args;

pub fn run(cx: &Cx<'_>, args: Args) -> anyhow::Result<()> {
    let info = cx.server.connect(None)?.kill(&cx.server.name(args.name))?;
    cx.print(&info, || exited(&info))
}
