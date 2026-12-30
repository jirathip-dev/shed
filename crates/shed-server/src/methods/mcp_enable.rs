use crate::call::{Call, Reply};
use crate::proto::McpEnableParams;
use crate::tools::registry;

pub(super) async fn call(cx: &mut Call<'_>) -> Reply {
    let McpEnableParams { name, enabled } = cx.params()?;
    cx.on_paths(move |paths| registry::enable(&paths.state, &name, enabled)).await
}
