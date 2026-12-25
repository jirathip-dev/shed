use std::path::Path;

use crate::lane::order::Driver;
use shed_proto::{DriverKind, ErrorCode, Policy, RpcError, RunParams};

fn bad(what: impl std::fmt::Display) -> RpcError {
    RpcError::new(ErrorCode::InvalidParams, what)
}

pub fn lane(p: &mut RunParams, state: &Path, providers: &Path) -> Result<Driver, RpcError> {
    let internal = |e: String| RpcError::new(ErrorCode::Internal, e);
    let cmd = std::mem::take(&mut p.cmd);
    let id = p.acp.as_deref().unwrap_or_default();
    let policy = p.policy.unwrap_or_default();
    p.policy = Some(policy);
    if policy == Policy::Judge && p.judge.is_empty() {
        return Err(bad("policy judge needs a judge command"));
    }
    let policy = super::setting::word(policy);
    let installed = crate::agents::list(state).map_err(|e| internal(e.to_string()))?;
    let adapter = installed
        .iter()
        .find(|a| a.id == id)
        .map(|a| a.cmd.as_slice());
    let catalog = crate::providers::Catalog::load(providers).0;
    let mut record = catalog.by_id(id).cloned().unwrap_or_default();
    if p.cloud.is_some() {
        record = crate::cloud::vm_record(record, p.effort.as_deref()).map_err(bad)?;
    }
    let chosen = if p.fork.is_some() || p.cloud.is_some() || p.questions {
        Err("ACP required".to_owned())
    } else {
        super::choose::choose(&record, policy, &cmd, adapter, p.meta.as_ref())
    };
    let kind = chosen
        .as_ref()
        .map_or(DriverKind::Acp, |_| DriverKind::Stream);
    let picked = (record.pick(kind, p.model.as_deref(), p.effort.as_deref())).map_err(bad)?;
    let account = p.account.as_deref();
    let account = account.or_else(|| (p.cloud.is_none()).then_some(shed_accounts::store::DEFAULT));
    if let (Some(model), Some(account)) = (&picked.session_model, account) {
        crate::models::listed(state, (id, account), model).map_err(bad)?;
    }
    let driver = match &chosen {
        Ok(_) => Driver::Stream,
        Err(why) if record.driver == DriverKind::Stream => Driver::Acp {
            why: Some(why.clone()),
        },
        Err(_) => Driver::default(),
    };
    let cmd = match (chosen, adapter) {
        (Ok(stream), _) => stream,
        (Err(_), _) if !cmd.is_empty() => cmd,
        (Err(_), _) if p.cloud.is_some() => crate::cloud::vm_agent(&record),
        (Err(_), Some(adapter)) => adapter.to_vec(),
        (Err(_), None) => {
            let ids: Vec<_> = installed.iter().map(|a| a.id.as_str()).collect();
            let ids = Some(ids.join(", ")).filter(|s| !s.is_empty());
            let ids = ids.unwrap_or_else(|| "none".to_owned());
            return Err(bad(format!(
                "ACP agent {id} is not installed; installed: {ids}; `shed agents add {id}`"
            )));
        }
    };
    p.env.extend(picked.env);
    if !record.env.contains_key("PATH") {
        crate::accounts::cli::discover(&record.agent, &mut p.env);
    }
    if let (Some(var), true) = (&record.caller_var, record.caller) {
        let named = record.env.get(var).map_or("shed", String::as_str);
        p.env.entry(var.clone()).or_insert_with(|| named.to_owned());
    }
    let exe = shed_core::host::exe().map_err(|e| internal(e.to_string()))?;
    let bridge = [
        exe.to_string_lossy().into_owned(),
        "acp-bridge".to_owned(),
        "--".to_owned(),
    ];
    p.cmd = [bridge.to_vec(), cmd, picked.args].concat();
    Ok(driver)
}

#[must_use]
pub fn sent(p: &RunParams) -> RunParams {
    let mut sent = p.clone();
    (sent.cmd, sent.env) = Default::default();
    sent
}

pub fn agent<A: AsRef<std::ffi::OsStr>>(
    program: &str,
    args: impl IntoIterator<Item = A>,
    cwd: &Path,
    account: &shed_accounts::env::Injected,
    wrap: &[String],
) -> std::io::Result<shed_core::runner::Piped> {
    let unset = account.unset.iter().map(String::as_str);
    let unset: Vec<_> = [crate::config::HIBERNATE_VAR]
        .into_iter()
        .chain(unset)
        .collect();
    let args = args
        .into_iter()
        .map(|a| a.as_ref().to_string_lossy().into_owned());
    let mut cmd = wrap.iter().cloned().chain([program.to_owned()]).chain(args);
    let program = cmd.next().unwrap_or_default();
    shed_core::runner::piped(&program, cmd, cwd, (&unset, &account.set))
}
