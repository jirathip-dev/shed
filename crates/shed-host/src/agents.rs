use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::Error;
pub use crate::proto::Agent;

/// The ACP registry `add` reads by default.
pub const REGISTRY: &str = "https://cdn.agentclientprotocol.com/registry/v1/latest/registry.json";

#[derive(Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct AgentsFile {
    agents: Vec<Agent>,
}

fn fail(e: impl std::fmt::Display) -> Error {
    Error::Agents(e.to_string())
}

#[must_use]
pub fn safe(s: &str) -> bool {
    !s.is_empty()
        && !s.starts_with('.')
        && s.chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'))
}

/// `agents.json` beside the state file `state`.
#[must_use]
pub fn file(state: &Path) -> PathBuf {
    state.with_file_name("agents.json")
}

pub fn list(state: &Path) -> Result<Vec<Agent>, Error> {
    match fs::read(file(state)) {
        Ok(bytes) => Ok(serde_json::from_slice::<AgentsFile>(&bytes)?.agents),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Vec::new()),
        Err(e) => Err(e.into()),
    }
}

fn save(state: &Path, mut agents: Vec<Agent>) -> Result<(), Error> {
    agents.sort_by(|a, b| a.id.cmp(&b.id));
    let path = file(state);
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
    let tmp = path.with_extension("json.tmp");
    let mut bytes = serde_json::to_vec_pretty(&AgentsFile { agents })?;
    bytes.push(b'\n');
    fs::write(&tmp, bytes)?;
    Ok(fs::rename(&tmp, &path)?)
}

fn run(program: &str, args: &[&Path]) -> Result<Vec<u8>, Error> {
    let cmd = format!("{program} {args:?}");
    let out =
        shed_core::runner::output(program, args, &[]).map_err(|e| fail(format!("{cmd}: {e}")))?;
    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr);
        return Err(fail(format!("{cmd} failed: {}", err.trim())));
    }
    Ok(out.stdout)
}

fn fetch(source: &str) -> Result<Vec<u8>, Error> {
    if source.starts_with("http://") || source.starts_with("https://") {
        run(
            "curl",
            &["-fsSL", "--max-time", "60", source].map(Path::new),
        )
    } else {
        Ok(fs::read(source)?)
    }
}

fn platform() -> String {
    let os = match std::env::consts::OS {
        "macos" => "darwin",
        os => os,
    };
    format!("{os}-{}", std::env::consts::ARCH)
}

fn strings(v: &Value) -> Vec<String> {
    v.as_array()
        .into_iter()
        .flatten()
        .filter_map(|s| s.as_str().map(str::to_owned))
        .collect()
}

fn with_env(entry: &Value, cmd: Vec<String>) -> Vec<String> {
    let Some(env) = entry["env"].as_object().filter(|e| !e.is_empty()) else {
        return cmd;
    };
    let vars = env
        .iter()
        .map(|(k, v)| format!("{k}={}", v.as_str().unwrap_or_default()));
    std::iter::once("env".to_owned())
        .chain(vars)
        .chain(cmd)
        .collect()
}

fn install_binary(entry: &Value, dir: &Path, say: &dyn Fn(&str)) -> Result<Vec<String>, Error> {
    let url = entry["archive"]
        .as_str()
        .ok_or_else(|| fail("no archive"))?;
    say(&format!("downloading {url}"));
    let archive = dir.join(url.rsplit('/').next().unwrap_or("archive"));
    fs::create_dir_all(dir)?;
    run(
        "curl",
        &["-fsSL".as_ref(), "-o".as_ref(), &archive, url.as_ref()],
    )?;
    if let Some(want) = entry["sha256"].as_str() {
        let sum = run("shasum", &["-a".as_ref(), "256".as_ref(), &archive])
            .or_else(|_| run("sha256sum", &[&archive]))?;
        let have = String::from_utf8_lossy(&sum);
        if have.split_whitespace().next() != Some(want) {
            fs::remove_file(&archive).ok();
            return Err(fail(format!("{url}: sha256 mismatch")));
        }
    }
    say(&format!("unpacking into {}", dir.display()));
    if Path::new(url)
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("zip"))
    {
        run("unzip", &["-oq".as_ref(), &archive, "-d".as_ref(), dir])?;
    } else {
        run("tar", &["-xf".as_ref(), &archive, "-C".as_ref(), dir])?;
    }
    fs::remove_file(&archive)?;
    let cmd = entry["cmd"].as_str().ok_or_else(|| fail("no cmd"))?;
    let program = dir.join(cmd.trim_start_matches("./"));
    let program = program.to_string_lossy().into_owned();
    Ok(std::iter::once(program)
        .chain(strings(&entry["args"]))
        .collect())
}

fn install_npx(package: &str, dir: &Path, say: &dyn Fn(&str)) -> Result<String, Error> {
    say(&format!("npm install {package}"));
    let prefix = format!("--prefix={}", dir.display());
    let args = ["install", "--no-audit", "--no-fund", &prefix, package];
    run("npm", &args.map(Path::new))?;
    let read = |p: PathBuf| serde_json::from_slice::<Value>(&fs::read(p).ok()?).ok();
    let program = read(dir.join("package.json")).and_then(|deps| {
        let name = deps.get("dependencies")?.as_object()?.keys().next()?;
        let at = dir.join("node_modules").join(name);
        let manifest = read(at.join("package.json"))?;
        let b = manifest.get("bin")?;
        let b = b.as_object().map_or(Some(b), |o| o.values().next())?;
        Some(at.join(b.as_str()?.trim_start_matches("./")))
    });
    let program =
        program.ok_or_else(|| fail(format!("{package}: no bin to run in its package.json")))?;
    Ok(program.to_string_lossy().into_owned())
}

fn listed<'r>(registry: &'r Value, id: &str) -> Option<&'r Value> {
    (registry.get("agents").and_then(Value::as_array).into_iter())
        .flatten()
        .find(|a| a["id"] == id)
}

fn text(entry: &Value, key: &str) -> Option<String> {
    entry[key]
        .as_str()
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
}

fn fill(agents: &mut [Agent], registry: &Value) -> bool {
    let mut changed = false;
    for agent in agents {
        let Some(entry) = listed(registry, &agent.id) else {
            continue;
        };
        for (slot, key) in [(&mut agent.name, "name"), (&mut agent.icon, "icon")] {
            if slot.is_none() {
                *slot = text(entry, key);
                changed |= slot.is_some();
            }
        }
    }
    changed
}

/// Install agent `id` from the registry at `source`; `update` moves an installed one to the registry's version.
pub fn add(
    state: &Path,
    id: &str,
    source: &str,
    update: bool,
    say: &dyn Fn(&str),
) -> Result<Agent, Error> {
    if !safe(id) {
        return Err(fail(format!("bad agent id {id:?}")));
    }
    let mut agents = list(state)?;
    say(&format!("reading {source}"));
    let registry = fetch(source).and_then(|b| Ok(serde_json::from_slice::<Value>(&b)?));
    if let Ok(registry) = &registry
        && fill(&mut agents, registry)
    {
        save(state, agents.clone())?;
    }
    let installed = agents.iter().find(|a| a.id == id).cloned();
    if let Some(a) = installed.as_ref().filter(|_| !update) {
        return Err(fail(format!(
            "{id} is installed at {}; rm it first to change versions",
            a.version
        )));
    }
    let registry = registry?;
    let entry =
        listed(&registry, id).ok_or_else(|| fail(format!("no agent {id:?} in {source}")))?;
    let version = entry["version"].as_str().unwrap_or_default().to_owned();
    if !safe(&version) {
        return Err(fail(format!("{id}: bad version {version:?}")));
    }
    if let Some(a) = installed.as_ref().filter(|a| a.version == version) {
        return Ok(a.clone());
    }
    let dist = &entry["distribution"];
    let binary = dist.get("binary").and_then(|b| b.get(platform()));
    let dir = state.with_file_name("agents").join(id).join(&version);
    let (distribution, cmd) = if let Some(binary) = binary.filter(|b| b.is_object()) {
        (
            "binary",
            with_env(binary, install_binary(binary, &dir, say)?),
        )
    } else if let Some(package) = dist.pointer("/npx/package").and_then(Value::as_str) {
        let args = strings(dist.pointer("/npx/args").unwrap_or(&Value::Null));
        let cmd = [
            vec!["node".to_owned(), install_npx(package, &dir, say)?],
            args,
        ];
        ("npx", with_env(&dist["npx"], cmd.concat()))
    } else if let Some(package) = dist.pointer("/uvx/package").and_then(Value::as_str) {
        let cmd = [
            vec!["uvx".to_owned(), package.to_owned()],
            strings(dist.pointer("/uvx/args").unwrap_or(&Value::Null)),
        ];
        ("uvx", with_env(&dist["uvx"], cmd.concat()))
    } else {
        return Err(fail(format!(
            "{id} has no binary for {}, npx or uvx",
            platform()
        )));
    };
    let agent = Agent {
        id: id.to_owned(),
        version,
        distribution: distribution.to_owned(),
        cmd,
        name: text(entry, "name"),
        icon: text(entry, "icon"),
    };
    agents.retain(|a| a.id != id);
    agents.push(agent.clone());
    save(state, agents)?;
    if let Some(old) = installed.filter(|a| safe(&a.version)) {
        let old = state.with_file_name("agents").join(id).join(old.version);
        if old.is_dir() {
            fs::remove_dir_all(&old)?;
        }
    }
    Ok(agent)
}

pub fn rm(state: &Path, id: &str) -> Result<Agent, Error> {
    let mut agents = list(state)?;
    let at = agents
        .iter()
        .position(|a| a.id == id)
        .ok_or_else(|| fail(format!("{id} is not installed")))?;
    let agent = agents.remove(at);
    save(state, agents)?;
    let dir = state.with_file_name("agents").join(id);
    if safe(id) && dir.is_dir() {
        fs::remove_dir_all(&dir)?;
    }
    Ok(agent)
}

const RECORD_TABLES_PROTOCOL: u32 = 7;
const LIMIT_ERRORS_PROTOCOL: u32 = 14;

pub fn for_client(method: crate::proto::Method, protocol: Option<u32>, mut value: Value) -> Value {
    let since = [
        ("session", RECORD_TABLES_PROTOCOL),
        ("calls", RECORD_TABLES_PROTOCOL),
        ("limit_errors", LIMIT_ERRORS_PROTOCOL),
    ];
    if method == crate::proto::Method::Agents {
        for agent in value.as_array_mut().into_iter().flatten() {
            if let Some(record) = agent.get_mut("provider").and_then(Value::as_object_mut) {
                record.retain(|k, _| !since.iter().any(|(s, at)| k == s && protocol < Some(*at)));
            }
        }
    }
    crate::older::fill(method, protocol, &mut value);
    value
}
