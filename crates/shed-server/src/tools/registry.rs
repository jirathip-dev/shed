use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io::Write as _;
use std::os::unix::fs::{DirBuilderExt as _, OpenOptionsExt as _};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};

use serde::{Deserialize, Serialize};
use shed_proto::tools::Source;
use shed_proto::{
    ErrorCode, MCP_SECRET_SCOPE, McpServerEntry, McpServerInfo, Ref, RpcError, looks_like_a_key,
};

static WRITE_LOCK: Mutex<()> = Mutex::new(());
static TMP_SEQ: AtomicU64 = AtomicU64::new(0);

#[derive(Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct McpFile {
    #[serde(default)]
    servers: Vec<McpServerEntry>,
}

fn bad(what: impl std::fmt::Display) -> RpcError {
    RpcError::new(ErrorCode::InvalidParams, what)
}

fn internal(what: impl std::fmt::Display) -> RpcError {
    RpcError::new(ErrorCode::Internal, what)
}

pub(crate) fn file(state: &Path) -> PathBuf {
    state.with_file_name("mcp-servers.json")
}

pub(crate) fn entries(state: &Path) -> Result<Vec<McpServerEntry>, RpcError> {
    let path = file(state);
    match fs::read(&path) {
        Ok(bytes) => {
            let mut file: McpFile = serde_json::from_slice(&bytes)
                .map_err(|e| internal(format!("{}: {e}", path.display())))?;
            file.servers.sort_by(|a, b| a.name.cmp(&b.name));
            Ok(file.servers)
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Vec::new()),
        Err(e) => Err(internal(format!("{}: {e}", path.display()))),
    }
}

fn save(state: &Path, mut servers: Vec<McpServerEntry>) -> Result<(), RpcError> {
    servers.sort_by(|a, b| a.name.cmp(&b.name));
    let path = file(state);
    if let Some(dir) = path.parent() {
        fs::DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(dir)
            .map_err(internal)?;
    }
    let seq = TMP_SEQ.fetch_add(1, Ordering::Relaxed);
    let tmp = path.with_file_name(format!("mcp-servers.{}.{seq}.tmp", crate::runner::pid()));
    let mut bytes = serde_json::to_vec_pretty(&McpFile { servers }).map_err(internal)?;
    bytes.push(b'\n');
    let write_and_rename = || -> std::io::Result<()> {
        let mut handle = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(&tmp)?;
        handle.write_all(&bytes)?;
        handle.flush()?;
        fs::rename(&tmp, &path)
    };
    write_and_rename().map_err(|e| {
        fs::remove_file(&tmp).ok();
        internal(e)
    })
}

fn validate(state: &Path, entry: &McpServerEntry) -> Result<(), RpcError> {
    if !crate::agents::safe(&entry.name) {
        return Err(bad(format!(
            "{:?} is not a server name: use A-Z, a-z, 0-9, '.', '_' and '-' (not starting with '.')",
            entry.name
        )));
    }
    if let Some(scope) = entry.keys.as_deref() {
        crate::secrets::scoped(state, Some(scope))?;
    }
    match &entry.source {
        Source::Stdio { command, .. } if command.trim().is_empty() => {
            return Err(bad(format!("server {}: empty command", entry.name)));
        }
        Source::Http { url, .. } | Source::Sse { url, .. } if url.trim().is_empty() => {
            return Err(bad(format!("server {}: empty url", entry.name)));
        }
        _ => {}
    }
    if let Some(why) = entry.source.bad_endpoint() {
        return Err(bad(format!("server {}: {why}", entry.name)));
    }
    if let Some(field) = entry.source.credential() {
        return Err(bad(format!(
            "server {}: {field} holds what looks like a key; save it with `shed secret set --scope {MCP_SECRET_SCOPE}` and pass it as a `secret:NAME` header or env var",
            entry.name
        )));
    }
    for (field, value) in entry.source.refs() {
        if field.trim().is_empty() {
            return Err(bad(format!("server {}: empty key name", entry.name)));
        }
        match value {
            Ref::Secret(s) if s.trim().is_empty() => {
                return Err(bad(format!(
                    "server {}: {field} has an empty secret name",
                    entry.name
                )));
            }
            Ref::Env(e) if e.trim().is_empty() => {
                return Err(bad(format!(
                    "server {}: {field} has an empty env name",
                    entry.name
                )));
            }
            Ref::Plain(p) if looks_like_a_key(p) => {
                return Err(bad(format!(
                    "server {}: {field} looks like a secret; save it with `shed secret set --scope {MCP_SECRET_SCOPE}` and reference it as `secret:NAME`",
                    entry.name
                )));
            }
            Ref::Secret(_) | Ref::Env(_) | Ref::Plain(_) => {}
        }
    }
    if entry
        .tools
        .as_ref()
        .is_some_and(|list| list.iter().any(|t| t.trim().is_empty()))
    {
        return Err(bad(format!(
            "server {}: empty tool name in tools",
            entry.name
        )));
    }
    Ok(())
}

fn redact_source(source: &Source) -> Source {
    let mut copy = source.masked();
    for value in copy.refs_mut().values_mut() {
        if matches!(value, Ref::Plain(_)) {
            *value = Ref::Plain("***".to_owned());
        }
    }
    copy
}

pub(crate) fn redact_tools(tools: &mut shed_proto::Tools) {
    for server in &mut tools.servers {
        server.source = redact_source(&server.source);
    }
}

fn saved_names<'a>(
    state: &Path,
    scope: &str,
    cache: &'a mut BTreeMap<String, BTreeSet<String>>,
) -> Result<&'a BTreeSet<String>, RpcError> {
    if !cache.contains_key(scope) {
        let store = crate::secrets::scoped(state, Some(scope))?;
        let saved = store.saved().map_err(crate::secrets::refused)?;
        let names = saved.into_iter().map(|s| s.name).collect();
        cache.insert(scope.to_owned(), names);
    }
    cache
        .get(scope)
        .ok_or_else(|| internal("missing cached secret scope"))
}

fn to_info(
    state: &Path,
    entry: &McpServerEntry,
    cache: &mut BTreeMap<String, BTreeSet<String>>,
) -> Result<McpServerInfo, RpcError> {
    let referenced: BTreeSet<&str> = entry
        .source
        .refs()
        .values()
        .filter_map(|v| match v {
            Ref::Secret(name) => Some(name.as_str()),
            Ref::Env(_) | Ref::Plain(_) => None,
        })
        .collect();
    let mut secrets = BTreeMap::new();
    if !referenced.is_empty() {
        let scope = entry.keys.as_deref().unwrap_or(MCP_SECRET_SCOPE);
        let known = saved_names(state, scope, cache)?;
        for name in referenced {
            secrets.insert(name.to_owned(), known.contains(name));
        }
    }
    Ok(McpServerInfo {
        name: entry.name.clone(),
        source: redact_source(&entry.source),
        tools: entry.tools.clone(),
        keys: entry.keys.clone(),
        enabled: entry.enabled,
        secrets,
    })
}

pub(crate) fn list(state: &Path) -> Result<Vec<McpServerInfo>, RpcError> {
    let all = entries(state)?;
    let mut cache = BTreeMap::new();
    all.iter().map(|e| to_info(state, e, &mut cache)).collect()
}

pub(crate) fn set(state: &Path, entry: &McpServerEntry) -> Result<McpServerInfo, RpcError> {
    validate(state, entry)?;
    let _guard = crate::lock(&WRITE_LOCK);
    let mut cache = BTreeMap::new();
    let info = to_info(state, entry, &mut cache)?;
    let mut all = entries(state)?;
    if let Some(slot) = all.iter_mut().find(|e| e.name == entry.name) {
        *slot = entry.clone();
    } else {
        all.push(entry.clone());
    }
    save(state, all)?;
    Ok(info)
}

pub(crate) fn enable(state: &Path, name: &str, enabled: bool) -> Result<McpServerInfo, RpcError> {
    let _guard = crate::lock(&WRITE_LOCK);
    let mut all = entries(state)?;
    let Some(slot) = all.iter_mut().find(|e| e.name == name) else {
        return Err(bad(format!("unknown mcp server {name:?}")));
    };
    slot.enabled = enabled;
    let updated = slot.clone();
    let mut cache = BTreeMap::new();
    let info = to_info(state, &updated, &mut cache)?;
    save(state, all)?;
    Ok(info)
}

pub(crate) fn remove(state: &Path, name: &str) -> Result<(), RpcError> {
    let _guard = crate::lock(&WRITE_LOCK);
    let mut all = entries(state)?;
    let before = all.len();
    all.retain(|e| e.name != name);
    if all.len() != before {
        save(state, all)?;
    }
    Ok(())
}
