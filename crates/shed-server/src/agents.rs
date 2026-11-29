//! The installed ACP agents: `agents.json` next to the state file, each pinned to the version the ACP
//! registry listed when it was added. Nothing upgrades an agent; `rm` and `add` again does.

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

fn safe(s: &str) -> bool {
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

/// The installed agents, by id; none when `agents.json` does not exist.
///
/// # Errors
/// [`Error::Io`] or [`Error::Json`] when the file cannot be read.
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

fn install_binary(entry: &Value, dir: &Path) -> Result<Vec<String>, Error> {
    let url = entry["archive"]
        .as_str()
        .ok_or_else(|| fail("no archive"))?;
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

fn install_npx(package: &str, dir: &Path) -> Result<String, Error> {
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

/// Installs agent `id` at the version the registry at `source` (a URL or a file) lists: this platform's
/// binary (unpacked under `agents/<id>/<version>/` beside the state file), else `npx` (npm installs it
/// there, `node` runs it), else `uvx`, with the entry's `name` and `icon`. Once the registry is read, each
/// installed agent missing a name or icon takes the registry's, its version and command unchanged.
///
/// # Errors
/// [`Error::Agents`] when it is installed already, the registry has no such agent or no distribution
/// shed runs here, or a download, checksum, unpack or `npm install` fails.
pub fn add(state: &Path, id: &str, source: &str) -> Result<Agent, Error> {
    if !safe(id) {
        return Err(fail(format!("bad agent id {id:?}")));
    }
    let mut agents = list(state)?;
    let registry = fetch(source).and_then(|b| Ok(serde_json::from_slice::<Value>(&b)?));
    if let Ok(registry) = &registry
        && fill(&mut agents, registry)
    {
        save(state, agents.clone())?;
    }
    if let Some(a) = agents.iter().find(|a| a.id == id) {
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
    let dist = &entry["distribution"];
    let binary = dist.get("binary").and_then(|b| b.get(platform()));
    let dir = state.with_file_name("agents").join(id).join(&version);
    let (distribution, cmd) = if let Some(binary) = binary.filter(|b| b.is_object()) {
        ("binary", with_env(binary, install_binary(binary, &dir)?))
    } else if let Some(package) = dist.pointer("/npx/package").and_then(Value::as_str) {
        let args = strings(dist.pointer("/npx/args").unwrap_or(&Value::Null));
        let cmd = [vec!["node".to_owned(), install_npx(package, &dir)?], args];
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
    agents.push(agent.clone());
    save(state, agents)?;
    Ok(agent)
}

/// Removes agent `id` (and its unpacked binary, if any).
///
/// # Errors
/// [`Error::Agents`] when it is not installed.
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
