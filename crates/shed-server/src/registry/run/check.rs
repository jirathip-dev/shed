use crate::call::invalid;
use shed_proto::{RpcError, RunParams};

fn none_of(refusals: &[(bool, &str)]) -> Result<(), RpcError> {
    let refused = refusals.iter().find(|(refused, _)| *refused);
    refused.map_or(Ok(()), |(_, why)| Err(invalid(why)))
}

pub(super) fn options(p: &RunParams) -> Result<(), RpcError> {
    let id = |id: &String| id.len() <= 64 && super::name::valid_name(id);
    let bad_id = !p.id.as_ref().is_none_or(id);
    let (acp, resume) = (p.acp.is_some(), p.resume.is_some());
    let (away, sandbox) = (p.machine.is_some(), p.sandbox.is_some());
    let not_fresh = p.warm || resume || p.replace || away;
    let fork = (p.fork.as_ref()).is_some_and(|f| f.trim().is_empty() || !acp || not_fresh);
    let warm = p.warm && (!acp || resume || !p.env.is_empty() || sandbox);
    let tuned = p.model.is_some() || p.effort.is_some();
    let (tools, servers) = (p.tools.is_some(), !p.mcp_servers.is_empty());
    let cloud = p.cloud.is_some();
    let cloud_options = !acp || p.warm || p.fork.is_some() || resume || sandbox || away;
    none_of(&[
        (bad_id, "id must match [A-Za-z0-9._-]{1,64}"),
        (
            fork,
            "fork needs a session ID and local acp without resume, replace or warm",
        ),
        (warm, "warm needs acp and takes no resume, env or sandbox"),
        (!acp && tuned, "model and effort need acp"),
        (!acp && p.questions, "questions need acp"),
        (
            tools && (!acp || p.warm || servers),
            "tools need acp and take no warm or mcp_servers",
        ),
        (!acp && p.no_default_mcp, "no_default_mcp needs acp"),
        (
            cloud && cloud_options,
            "cloud needs acp without warm, fork, resume, sandbox or machine",
        ),
        (
            cloud && (tools || servers),
            "cloud takes no tools or mcp_servers: they need this host's programs and keys, which no VM gets",
        ),
    ])
}

pub(super) fn checked(p: &RunParams) -> Result<(), RpcError> {
    let zero = p.rows == Some(0) || p.cols == Some(0) || p.mem_max_mb == Some(0);
    let unnamed = p.labels.keys().any(|k| k.is_empty() || k.contains('='));
    none_of(&[
        (p.cmd.is_empty(), "empty cmd"),
        (!p.cwd.is_absolute(), "cwd must be absolute"),
        (zero, "rows, cols and mem_max_mb must be at least 1"),
        (unnamed, "label keys must be non-empty and have no '='"),
    ])?;
    crate::mcp::mcp_servers(&p.mcp_servers).map_err(invalid)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fork_warm_resume_and_tools_exclude_each_other_in_every_combination() {
        for bits in 0_u32..1 << 12 {
            let on = |bit: u32| bits >> bit & 1 == 1;
            let text = |bit: u32| on(bit).then(|| "x".to_owned());
            let env = on(10).then(|| ("K".to_owned(), "v".to_owned()));
            let some = RunParams {
                acp: text(0),
                resume: text(1),
                model: text(2),
                effort: text(3),
                machine: text(4),
                warm: on(5),
                replace: on(6),
                no_default_mcp: on(7),
                tools: on(8).then(Default::default),
                mcp_servers: vec![serde_json::Value::Null; usize::from(on(9))],
                env: env.into_iter().collect(),
                sandbox: on(11).then(Default::default),
                ..RunParams::default()
            };
            for fork in [None, Some("p"), Some(" ")] {
                let p = RunParams {
                    fork: fork.map(str::to_owned),
                    ..some.clone()
                };
                let fresh = !p.warm && !p.replace && p.resume.is_none() && p.machine.is_none();
                let forks = fork.is_none_or(|parent| parent == "p" && fresh);
                let plain = p.resume.is_none() && p.env.is_empty() && p.sandbox.is_none();
                let tools = p.tools.is_none() || (!p.warm && p.mcp_servers.is_empty());
                let agent = fork.is_some() || p.warm || p.model.is_some() || p.effort.is_some();
                let agent = agent || p.tools.is_some() || p.no_default_mcp;
                let want = forks && (!p.warm || plain) && tools && (p.acp.is_some() || !agent);
                assert_eq!(options(&p).is_ok(), want, "{p:?}");
            }
        }
    }

    #[test]
    fn questions_need_an_acp_agent() {
        let mut p = RunParams {
            questions: true,
            ..RunParams::default()
        };
        assert_eq!(
            options(&p).unwrap_err().message,
            "INVALID_PARAMS: questions need acp"
        );
        p.acp = Some("agent".into());
        assert!(options(&p).is_ok());
    }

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
