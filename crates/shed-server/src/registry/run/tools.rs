use std::collections::BTreeSet;
use std::path::Path;

use shed_proto::{ErrorCode, Provider, RpcError, RunParams, Tools};

use crate::registry::Registry;
use crate::tools::{Host, Proxied, acp, can, plan};

pub(crate) fn record(providers: &Path, id: &str) -> Provider {
    let catalog = crate::providers::Catalog::load(providers).0;
    catalog.by_id(id).cloned().unwrap_or_else(|| Provider {
        id: id.to_owned(),
        ..Provider::default()
    })
}

pub(crate) fn secrets(state: &Path, tools: &Tools) -> Result<BTreeSet<String>, RpcError> {
    if !(tools.servers.iter()).any(|s| {
        s.source
            .refs()
            .values()
            .any(|r| matches!(r, shed_proto::Ref::Secret(_)))
    }) {
        return Ok(BTreeSet::new());
    }
    let store = crate::secrets::scoped(state, tools.keys.as_deref())?;
    let saved = store.saved().map_err(crate::secrets::refused)?;
    Ok(saved.into_iter().map(|s| s.name).collect())
}

impl Registry {
    pub(super) fn tools(&self, p: &mut RunParams, name: &str) -> Result<(), RpcError> {
        let Some(tools) = &p.tools else {
            return Ok(());
        };
        let record = record(&self.providers, p.acp.as_deref().unwrap_or_default());
        let host = Host::new(secrets(&self.path, tools)?);
        let planned = plan(tools, can(&record, &self.path), &host);
        if !planned.missing.is_empty() {
            return Err(RpcError::new(ErrorCode::ToolsMissing, planned.refusal()));
        }
        let exe = std::env::current_exe().map_err(|e| RpcError::new(ErrorCode::Internal, e))?;
        let proxied = Proxied {
            exe: &exe.to_string_lossy(),
            socket: &self.socket.to_string_lossy(),
            terminal: name,
        };
        p.mcp_servers = acp(&planned.servers, &proxied);
        Ok(())
    }

    pub(crate) fn tools_of(&self, name: &str) -> Result<Tools, RpcError> {
        let entry = self.entry(name)?;
        let none = || {
            RpcError::new(
                ErrorCode::InvalidParams,
                format!("{name} was run with no tools"),
            )
        };
        entry.tools.clone().ok_or_else(none)
    }
}
