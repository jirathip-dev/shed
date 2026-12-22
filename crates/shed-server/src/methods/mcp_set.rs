use crate::call::{Call, Reply, blocking, json};
use crate::lock;
use crate::proto::McpServerEntry;
use crate::tools::registry;

pub(super) async fn call(cx: &mut Call<'_>) -> Reply {
    let entry: McpServerEntry = cx.params()?;
    let state = lock(cx.registry).path.clone();
    let saved = blocking(move || registry::set(&state, &entry)).await??;
    json(&saved)
}
