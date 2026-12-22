use std::fs;
use std::io::Read as _;
use std::path::Path;

use shed_proto::tools::Source;
use shed_proto::{
    ErrorCode, McpServerEntry, Ref, RpcError, RunParams, Tools, merge, parse, parse_mcp_json,
};

fn bad(what: impl std::fmt::Display) -> RpcError {
    RpcError::new(ErrorCode::InvalidParams, what)
}

const MAX_PROJECT_FILE: u64 = 1 << 20;

fn read_opt(path: &Path) -> Result<Option<String>, RpcError> {
    use rustix::fs::{Mode, OFlags};
    let failed = |e: std::io::Error| bad(format!("{}: {e}", path.display()));
    let flags = OFlags::RDONLY | OFlags::NONBLOCK | OFlags::CLOEXEC;
    let handle = match rustix::fs::open(path, flags, Mode::empty()) {
        Ok(fd) => fs::File::from(fd),
        Err(rustix::io::Errno::NOENT) => return Ok(None),
        Err(e) => return Err(failed(e.into())),
    };
    if !handle.metadata().map_err(failed)?.is_file() {
        return Err(bad(format!("{}: not a regular file", path.display())));
    }
    let mut text = String::new();
    handle
        .take(MAX_PROJECT_FILE + 1)
        .read_to_string(&mut text)
        .map_err(failed)?;
    if u64::try_from(text.len()).map_or(true, |n| n > MAX_PROJECT_FILE) {
        return Err(bad(format!(
            "{}: larger than {MAX_PROJECT_FILE} bytes",
            path.display()
        )));
    }
    Ok(Some(text))
}

fn host_defaults(state: &Path) -> Result<Option<Tools>, RpcError> {
    let servers: Vec<_> = super::registry::entries(state)?
        .into_iter()
        .filter(|e| e.enabled)
        .map(McpServerEntry::into_server)
        .collect();
    if servers.is_empty() {
        Ok(None)
    } else {
        Ok(Some(Tools {
            servers,
            ..Tools::default()
        }))
    }
}

fn untrusted(mut tools: Tools) -> Result<Tools, RpcError> {
    let reads_keys =
        |s: &&shed_proto::Server| (s.source.refs().values()).any(|r| !matches!(r, Ref::Plain(_)));
    if let Some(server) = tools.servers.iter().find(reads_keys) {
        return Err(bad(format!(
            "project server {} reads a secret or env key: trust the project (--trust-project) or skip it (--no-default-mcp)",
            server.name
        )));
    }
    let runs_a_command = |s: &&shed_proto::Server| matches!(s.source, Source::Stdio { .. });
    if let Some(server) = tools.servers.iter().find(runs_a_command) {
        return Err(bad(format!(
            "project server {} runs a command: trust the project (--trust-project) or skip it (--no-default-mcp)",
            server.name
        )));
    }
    tools.keys = None;
    for server in &mut tools.servers {
        server.keys = None;
    }
    for cli in &mut tools.clis {
        (cli.min, cli.probe) = (None, Vec::new());
    }
    Ok(tools)
}

pub(crate) fn project(
    cwd: &Path,
    role: Option<&str>,
    trusted: bool,
) -> Result<Option<Tools>, RpcError> {
    let listed = listed(cwd, role)?;
    if trusted {
        return Ok(listed);
    }
    listed.map(untrusted).transpose()
}

fn listed(cwd: &Path, role: Option<&str>) -> Result<Option<Tools>, RpcError> {
    let toml_path = cwd.join(".agents/tools.toml");
    let mcp_path = cwd.join(".mcp.json");
    let toml = read_opt(&toml_path)?;
    let mcp = read_opt(&mcp_path)?;
    let tools = match (toml, mcp) {
        (Some(toml), mcp) => {
            let listed = parse(&toml, mcp.as_deref().unwrap_or("{}")).map_err(bad)?;
            role.map_or_else(|| listed.unrestricted(), |r| listed.for_role(r))
        }
        (None, Some(mcp)) => parse_mcp_json(&mcp).map_err(bad)?,
        (None, None) => return Ok(None),
    };
    for server in &tools.servers {
        if let Some(why) = server.source.bad_endpoint() {
            return Err(bad(format!("project server {}: {why}", server.name)));
        }
    }
    Ok(Some(tools))
}

fn fold_layers(layers: impl IntoIterator<Item = Option<Tools>>) -> Tools {
    let mut acc = Tools::default();
    for layer in layers.into_iter().flatten() {
        acc = merge(acc, layer);
    }
    acc
}

pub(crate) fn resolve(
    state: &Path,
    cwd: Option<&Path>,
    role: Option<&str>,
    run: Option<Tools>,
    (no_default_mcp, trusted): (bool, bool),
) -> Result<Tools, RpcError> {
    if no_default_mcp {
        return Ok(fold_layers([run]));
    }
    let host = host_defaults(state)?;
    let proj = match cwd {
        Some(dir) => project(dir, role, trusted)?,
        None => None,
    };
    Ok(fold_layers([host, proj, run]))
}

pub(crate) fn for_run(state: &Path, p: &RunParams) -> Result<Tools, RpcError> {
    if p.no_default_mcp {
        return Ok(fold_layers([p.tools.clone()]));
    }
    if let Some(id) = p.resume.as_deref().or(p.fork.as_deref())
        && let Some(saved) = crate::lane::sessions::read(state, id)
    {
        if let Some(base) = saved.tools {
            return Ok(fold_layers([Some(base), p.tools.clone()]));
        }
        if saved.no_default_mcp {
            return Ok(fold_layers([p.tools.clone()]));
        }
    }
    resolve(
        state,
        Some(&p.cwd),
        None,
        p.tools.clone(),
        (false, p.trust_project),
    )
}
