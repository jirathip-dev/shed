use std::collections::BTreeMap;
use std::path::Path;
use std::time::Duration;

use shed_proto::{AgentConfig, CheckParams, CheckReply, Cli, ErrorCode, Missing, RpcError, Version, Why};
use shed_proto::tools::Kind;

use crate::call::{Call, Reply, blocking, json};
use crate::lock;
use crate::registry::run::tools::{record, secrets};
use crate::tools::{Host, Proxied, acp, can, plan, resolve};

const PROBE: Duration = Duration::from_secs(5);

async fn probe(cli: &Cli, min: &Version) -> Option<Why> {
    let (cmd, env) = (cli.probe(), BTreeMap::new());
    let ran = shed_core::runner::exec(&cmd, Path::new("/"), &env, Vec::new(), PROBE, 1 << 16);
    let Ok((status, out, err)) = ran.await else {
        return Some(Why::ProbeFailed { exit: -1 });
    };
    if !status.success() {
        return Some(Why::ProbeFailed {
            exit: status.code().unwrap_or(-1),
        });
    }
    let said = if out.is_empty() { err } else { out };
    let first = String::from_utf8_lossy(&said).lines().next().unwrap_or_default().to_owned();
    match Version::find(&first) {
        None => Some(Why::ProbeFailed { exit: 0 }),
        Some(found) if found < *min => Some(Why::TooOld {
            found: found.to_string(),
            min: min.to_string(),
        }),
        Some(_) => None,
    }
}

pub(super) async fn call(cx: &mut Call<'_>) -> Reply {
    let CheckParams {
        agent,
        tools,
        cwd,
        no_default_mcp,
        trust_project,
    } = cx.params()?;
    let (state, providers, socket, hooks) = {
        let reg = lock(cx.registry);
        (reg.path.clone(), reg.providers.clone(), reg.socket().to_owned(), reg.hooks())
    };
    let explicit = (!tools.servers.is_empty()
        || !tools.clis.is_empty()
        || !tools.overrides.is_empty()
        || tools.keys.is_some())
    .then_some(tools);
    let looked = state.clone();
    let (tools, names) = blocking(move || -> Result<_, RpcError> {
        let resolved = resolve::resolve(
            &looked,
            cwd.as_deref(),
            None,
            explicit,
            (no_default_mcp, trust_project),
        )?;
        let names = secrets(&looked, &resolved)?;
        Ok((resolved, names))
    })
    .await??;
    let record = record(&providers, &agent);
    let mut planned = plan(&tools, can(&record, &state), &Host::new(names));
    let gone: Vec<&str> = planned.missing.iter().map(|m| m.name.as_str()).collect();
    let floors = (tools.clis.iter()).filter(|c| !gone.contains(&c.name.as_str()));
    let mut old = Vec::new();
    for cli in floors {
        if let Some(why) = match &cli.min {
            Some(min) => probe(cli, min).await,
            None => None,
        } {
            old.push(Missing {
                kind: Kind::Cli,
                name: cli.name.clone(),
                why,
            });
        }
    }
    planned.missing.extend(old);
    let exe = shed_core::host::exe().map_err(crate::call::io_error)?;
    let proxied = Proxied {
        exe: &exe.to_string_lossy(),
        socket: &socket.to_string_lossy(),
        terminal: "{terminal}",
    };
    let none = || RpcError::new(ErrorCode::Internal, "no agent bridge in this server");
    let text = (hooks.ok_or_else(none)?.config)(&record, &acp(&planned.servers, &proxied));
    json(&CheckReply {
        servers: planned.loaded(),
        config: planned.missing.is_empty().then_some(AgentConfig { text }),
        missing: planned.missing,
    })
}
