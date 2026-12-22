use crate::call::{Call, Reply, blocking, json};
use crate::lock;
use crate::proto::McpEnableParams;
use crate::tools::registry;

pub(super) async fn call(cx: &mut Call<'_>) -> Reply {
    let McpEnableParams { name, enabled } = cx.params()?;
    let state = lock(cx.registry).path.clone();
    let saved = blocking(move || registry::enable(&state, &name, enabled)).await??;
    json(&saved)
}
