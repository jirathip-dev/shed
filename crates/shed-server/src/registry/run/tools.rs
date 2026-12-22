use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use shed_proto::{ErrorCode, Provider, RpcError, RunParams, Tools};

use crate::registry::Registry;
use crate::tools::{Host, Planned, Proxied, acp, can, plan, resolve};

pub(crate) fn record(providers: &Path, id: &str) -> Provider {
    let catalog = crate::providers::Catalog::load(providers).0;
    catalog.by_id(id).cloned().unwrap_or_else(|| Provider {
        id: id.to_owned(),
        ..Provider::default()
    })
}

pub(crate) fn secrets(
    state: &Path,
    tools: &Tools,
) -> Result<BTreeMap<Option<String>, BTreeSet<String>>, RpcError> {
    let mut scopes = BTreeSet::new();
    for server in &tools.servers {
        let uses_secret = server
            .source
            .refs()
            .values()
            .any(|r| matches!(r, shed_proto::Ref::Secret(_)));
        if uses_secret {
            let scope = server
                .keys
                .as_deref()
                .or(tools.keys.as_deref())
                .map(str::to_owned);
            scopes.insert(scope);
        }
    }
    let mut out = BTreeMap::new();
    for scope in scopes {
        let store = crate::secrets::scoped(state, scope.as_deref())?;
        let saved = store.saved().map_err(crate::secrets::refused)?;
        let names = saved.into_iter().map(|s| s.name).collect();
        out.insert(scope, names);
    }
    Ok(out)
}

impl Registry {
    pub(super) fn tools(&self, p: &mut RunParams) -> Result<Option<Planned>, RpcError> {
        let Some(agent) = p.acp.as_deref() else {
            return Ok(None);
        };
        let mut resolved = resolve::for_run(&self.path, p)?;
        if !p.mcp_servers.is_empty() {
            let explicit: BTreeSet<&str> = p
                .mcp_servers
                .iter()
                .filter_map(|v| v.get("name").and_then(serde_json::Value::as_str))
                .collect();
            resolved
                .servers
                .retain(|s| !explicit.contains(s.name.as_str()));
        }
        let mut planned = None;
        if !resolved.servers.is_empty() || !resolved.clis.is_empty() {
            let record = record(&self.providers, agent);
            let host = Host::new(secrets(&self.path, &resolved)?);
            let plan = plan(&resolved, can(&record, &self.path), &host);
            if !plan.missing.is_empty() {
                return Err(RpcError::new(ErrorCode::ToolsMissing, plan.refusal()));
            }
            planned = Some(plan);
        }
        p.tools = Some(resolved);
        Ok(planned)
    }

    pub(super) fn wire(
        &self,
        p: &mut RunParams,
        planned: Option<Planned>,
        name: &str,
    ) -> Result<(), RpcError> {
        let Some(planned) = planned else {
            return Ok(());
        };
        let exe = std::env::current_exe().map_err(|e| RpcError::new(ErrorCode::Internal, e))?;
        let proxied = Proxied {
            exe: &exe.to_string_lossy(),
            socket: &self.socket.to_string_lossy(),
            terminal: name,
        };
        let mut servers = acp(&planned.servers, &proxied);
        servers.extend(std::mem::take(&mut p.mcp_servers));
        p.mcp_servers = servers;
        Ok(())
    }

    pub(crate) fn tools_of(&self, name: &str) -> Result<Tools, RpcError> {
        let resolved_name = self.named(name);
        let entry = self.entry(&resolved_name)?;
        let none = || {
            RpcError::new(
                ErrorCode::InvalidParams,
                format!("{name} was run with no tools"),
            )
        };
        entry
            .tools
            .as_ref()
            .filter(|t| !t.servers.is_empty())
            .cloned()
            .ok_or_else(none)
    }
}
