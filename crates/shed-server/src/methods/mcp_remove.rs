use crate::call::{Call, Reply, blocking, empty};
use crate::lock;
use crate::proto::McpRemoveParams;
use crate::tools::registry;

pub(super) async fn call(cx: &mut Call<'_>) -> Reply {
    let McpRemoveParams { name } = cx.params()?;
    let state = lock(cx.registry).path.clone();
    blocking(move || registry::remove(&state, &name)).await??;
    Ok(empty())
}
