use shed_host::proto::Method;

use crate::cx::Cx;
use crate::out;

pub use crate::account::Named as Args;

pub fn run(cx: &Cx<'_>, args: Args) -> anyhow::Result<()> {
    let mut shed = cx.server.connect(None)?;
    let named = args.on(cx);
    let _: serde_json::Value = shed.call(Method::AccountRm, &named)?;
    out::line(format_args!("{}/{} removed", named.provider, named.name));
    Ok(())
}
