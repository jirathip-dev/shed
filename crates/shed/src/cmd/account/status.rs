use shed_host::proto::{Account, Method};

use crate::cx::Cx;

pub use crate::account::Named as Args;

pub fn run(cx: &Cx<'_>, args: Args) -> anyhow::Result<()> {
    let mut shed = cx.server.connect(None)?;
    let named = args.on(cx);
    let account: Account = shed.call(Method::AccountStatus, &named)?;
    crate::account::shown(cx, &account)
}
