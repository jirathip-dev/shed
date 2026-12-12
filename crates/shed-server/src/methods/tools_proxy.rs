use shed_proto::ProxyParams;

use crate::call::{Call, Reply, blocking, json};
use crate::tools::resolved;

pub(super) async fn call(cx: &mut Call<'_>) -> Reply {
    let ProxyParams { terminal, server } = cx.params()?;
    let (tools, state) = {
        let reg = cx.reg()?;
        (reg.tools_of(&terminal)?, reg.path.clone())
    };
    let server = blocking(move || resolved(&tools, &server, &state)).await??;
    json(&server)
}
