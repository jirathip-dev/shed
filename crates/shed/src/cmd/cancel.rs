use shed_client::Calls as _;

use crate::cx::{Cx, On};

pub const ON: On = On::Link;

pub use crate::args::Terminal as Args;

pub fn run(cx: &Cx<'_>, args: Args) -> anyhow::Result<()> {
    let name = cx.server.name(args.name);
    cx.to_acp(&name, |c| c.cancel(&name))
}
