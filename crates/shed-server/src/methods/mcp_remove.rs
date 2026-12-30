use crate::call::{Call, Reply, empty};
use crate::proto::McpRemoveParams;
use crate::tools::registry;

pub(super) async fn call(cx: &mut Call<'_>) -> Reply {
    let McpRemoveParams { name } = cx.params()?;
    cx.on_paths(move |paths| registry::remove(&paths.state, &name)).await?;
    Ok(empty())
}
