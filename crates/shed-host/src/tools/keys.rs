use std::path::Path;

use crate::call::invalid;
use shed_proto::{Ref, RpcError, Server, Tools};

pub fn resolved(tools: &Tools, name: &str, state: &Path) -> Result<Server, RpcError> {
    let listed = tools.servers.iter().find(|s| s.name == name);
    let mut server = listed
        .cloned()
        .ok_or_else(|| invalid(format!("server {name} is not in the terminal's tools")))?;
    let scope = server.keys.as_deref().or(tools.keys.as_deref());
    let store = crate::secrets::scoped(state, scope)?;
    for (key, value) in server.source.refs_mut() {
        let read = match value {
            Ref::Plain(_) => continue,
            Ref::Secret(secret) => {
                let got = store.get(secret).map_err(crate::secrets::refused)?;
                got.map(|s| s.expose().to_owned())
            }
            Ref::Env(var) => crate::config::var(var),
        };
        let read = read.ok_or_else(|| invalid(format!("{key} of {name}: its key is gone")))?;
        *value = Ref::Plain(read);
    }
    Ok(server)
}
