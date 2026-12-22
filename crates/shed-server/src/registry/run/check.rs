use shed_proto::{ErrorCode, RpcError, RunParams};

fn bad(what: &str) -> RpcError {
    RpcError::new(ErrorCode::InvalidParams, what)
}

pub(super) fn options(p: &RunParams) -> Result<(), RpcError> {
    let id = |id: &String| id.len() <= 64 && super::name::valid_name(id);
    if !p.id.as_ref().is_none_or(id) {
        return Err(bad("id must match [A-Za-z0-9._-]{1,64}"));
    }
    if let Some(parent) = &p.fork
        && (parent.trim().is_empty()
            || p.acp.is_none()
            || p.warm
            || p.resume.is_some()
            || p.replace
            || p.machine.is_some())
    {
        return Err(bad(
            "fork needs a session ID and local acp without resume, replace or warm",
        ));
    }
    if p.warm && (p.acp.is_none() || p.resume.is_some() || !p.env.is_empty() || p.sandbox.is_some())
    {
        return Err(bad("warm needs acp and takes no resume, env or sandbox"));
    }
    if p.acp.is_none() && (p.model.is_some() || p.effort.is_some()) {
        return Err(bad("model and effort need acp"));
    }
    if p.tools.is_some() && (p.acp.is_none() || p.warm || !p.mcp_servers.is_empty()) {
        return Err(bad("tools need acp and take no warm or mcp_servers"));
    }
    if p.no_default_mcp && p.acp.is_none() {
        return Err(bad("no_default_mcp needs acp"));
    }
    Ok(())
}

pub(super) fn checked(p: &RunParams) -> Result<(), RpcError> {
    if p.cmd.is_empty() {
        return Err(bad("empty cmd"));
    }
    if !p.cwd.is_absolute() {
        return Err(bad("cwd must be absolute"));
    }
    if p.rows == Some(0) || p.cols == Some(0) || p.mem_max_mb == Some(0) {
        return Err(bad("rows, cols and mem_max_mb must be at least 1"));
    }
    if p.labels.keys().any(|k| k.is_empty() || k.contains('=')) {
        return Err(bad("label keys must be non-empty and have no '='"));
    }
    crate::drivers::acp::mcp_servers(&p.mcp_servers).map_err(|e| bad(&e))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn native_fork_requires_fresh_local_acp() {
        let base = RunParams {
            acp: Some("agent".into()),
            fork: Some("parent".into()),
            ..RunParams::default()
        };
        assert!(options(&base).is_ok());
        for bad in [
            RunParams {
                warm: true,
                ..base.clone()
            },
            RunParams {
                replace: true,
                ..base.clone()
            },
            RunParams {
                acp: None,
                ..base.clone()
            },
            RunParams {
                resume: Some("parent".into()),
                ..base.clone()
            },
            RunParams {
                machine: Some("remote".into()),
                ..base.clone()
            },
            RunParams {
                fork: Some(" ".into()),
                ..base
            },
        ] {
            assert!(options(&bad).is_err());
        }
    }
}
