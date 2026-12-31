use crate::cx::{Cx, On};

pub const ON: On = On::Ssh;

pub use crate::args::Terminal as Args;

pub fn run(cx: &Cx<'_>, Args { name }: Args) -> anyhow::Result<()> {
    crate::attach::attach(cx.server.connect(None)?, &name)
}
