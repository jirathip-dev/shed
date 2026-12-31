use crate::call::{Call, Reply};
use crate::proto::McpServerEntry;
use crate::tools::registry;

pub(super) async fn call(cx: &mut Call<'_>) -> Reply {
    let entry: McpServerEntry = cx.params()?;
    cx.on_paths(move |paths| registry::set(&paths.state, &entry)).await
}
