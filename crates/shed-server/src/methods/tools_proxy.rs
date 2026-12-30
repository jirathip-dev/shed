use shed_proto::ProxyParams;

use crate::call::{Call, Reply};
use crate::tools::resolved;

pub(super) async fn call(cx: &mut Call<'_>) -> Reply {
    let ProxyParams { terminal, server } = cx.params()?;
    let tools = cx.reg()?.tools_of(&terminal)?;
    cx.on_paths(move |paths| resolved(&tools, &server, &paths.state)).await
}
