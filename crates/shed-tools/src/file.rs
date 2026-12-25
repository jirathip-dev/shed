use std::collections::BTreeMap;

use serde::Deserialize;
use serde_json::Value;

use crate::{Cli, Ref, Refs, Server, ServerOverride, Source, Tools, Version};

/// Why a `tools.toml` or `.mcp.json` was refused.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("tools.toml: {0}")]
    Toml(#[from] toml::de::Error),
    #[error(".mcp.json: {0}")]
    Json(#[from] serde_json::Error),
    #[error("tools.toml: version {0} is not 1")]
    Version(u32),
    #[error("tools.toml: server {0} is not in .mcp.json's mcpServers")]
    Unknown(String),
    #[error(".mcp.json: server {0} is not a stdio, http or sse server")]
    Shape(String),
    #[error("tools.toml: server {server} {key}: {value:?} is not secret:NAME or env:NAME")]
    NotARef {
        server: String,
        key: String,
        value: String,
    },
    #[error(
        ".mcp.json: server {server} {key} holds what looks like a key: name it as ${{VAR}} and list it in tools.toml"
    )]
    Token { server: String, key: String },
    #[error(
        ".mcp.json: server {server} {key} holds what looks like a key: pass it in a header or env value named in tools.toml"
    )]
    Credential { server: String, key: &'static str },
    #[error("tools.toml: server {0} is listed twice")]
    Twice(String),
    #[error(".mcp.json: server {server} {key}: only a whole ${{VAR}} is a reference")]
    Partial { server: String, key: String },
    #[error("tools.toml: cli {0}: {1}")]
    Cli(String, String),
}

/// The roles an entry is for; `None`: every role.
pub type Roles = Option<Vec<String>>;

/// A repo's whole list, each entry with the roles it is for.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Listed {
    /// The servers, each with its roles.
    pub servers: Vec<(Server, Roles)>,
    /// The CLIs, each with its roles.
    pub clis: Vec<(Cli, Roles)>,
    /// Per-server overrides (e.g. `enabled = false` or narrower `tools` for inherited servers), each with its roles.
    pub overrides: Vec<(ServerOverride, Roles)>,
}

impl Listed {
    fn select(&self, keep: impl Fn(&Roles) -> bool) -> Tools {
        Tools {
            servers: (self.servers.iter())
                .filter(|(_, roles)| keep(roles))
                .map(|(s, _)| s.clone())
                .collect(),
            clis: (self.clis.iter())
                .filter(|(_, roles)| keep(roles))
                .map(|(c, _)| c.clone())
                .collect(),
            keys: None,
            overrides: (self.overrides.iter())
                .filter(|(_, roles)| keep(roles))
                .map(|(o, _)| o.clone())
                .collect(),
        }
    }

    /// The servers, CLIs and overrides `role` gets, with no key scope.
    #[must_use]
    pub fn for_role(&self, role: &str) -> Tools {
        self.select(|roles| roles.as_ref().is_none_or(|r| r.iter().any(|r| r == role)))
    }

    /// The servers, CLIs and overrides with no `roles` restriction, with no key scope.
    #[must_use]
    pub fn unrestricted(&self) -> Tools {
        self.select(Option::is_none)
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct File {
    version: u32,
    #[serde(default)]
    server: Vec<ServerEntry>,
    #[serde(default)]
    cli: Vec<CliEntry>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ServerEntry {
    name: String,
    roles: Option<Vec<String>>,
    enabled: Option<bool>,
    tools: Option<Vec<String>>,
    #[serde(default)]
    env: BTreeMap<String, String>,
    #[serde(default)]
    headers: BTreeMap<String, String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct CliEntry {
    name: String,
    min: Option<String>,
    #[serde(default)]
    probe: Vec<String>,
    roles: Option<Vec<String>>,
}

#[derive(Deserialize)]
struct McpJson {
    #[serde(rename = "mcpServers", default)]
    servers: BTreeMap<String, Value>,
}

/// The list in `tools_toml` (a repo's `.agents/tools.toml`), its servers defined by `mcp_json` (its `.mcp.json`).
pub fn parse(tools_toml: &str, mcp_json: &str) -> Result<Listed, Error> {
    let file: File = toml::from_str(tools_toml)?;
    if file.version != 1 {
        return Err(Error::Version(file.version));
    }
    let defined: McpJson = serde_json::from_str(mcp_json)?;
    let mut listed = Listed::default();
    let mut seen = std::collections::BTreeSet::new();
    for entry in file.server {
        if !seen.insert(entry.name.clone()) {
            return Err(Error::Twice(entry.name));
        }
        if entry.enabled == Some(false) {
            listed.overrides.push((
                ServerOverride {
                    name: entry.name,
                    enabled: Some(false),
                    tools: None,
                },
                entry.roles,
            ));
            continue;
        }
        let Some(definition) = defined.servers.get(&entry.name) else {
            if entry.tools.is_some() && entry.env.is_empty() && entry.headers.is_empty() {
                listed.overrides.push((
                    ServerOverride {
                        name: entry.name,
                        enabled: entry.enabled,
                        tools: entry.tools,
                    },
                    entry.roles,
                ));
                continue;
            }
            return Err(Error::Unknown(entry.name));
        };
        let mut source = source(&entry.name, definition)?;
        let refs = source.refs_mut();
        for (key, value) in entry.env.into_iter().chain(entry.headers) {
            let named = reference(&value).ok_or_else(|| Error::NotARef {
                server: entry.name.clone(),
                key: key.clone(),
                value,
            })?;
            refs.insert(key, named);
        }
        let server = Server {
            name: entry.name,
            source,
            tools: entry.tools,
            keys: None,
        };
        listed.servers.push((server, entry.roles));
    }
    for entry in file.cli {
        let min = (entry.min.map(|m| m.parse::<Version>()).transpose())
            .map_err(|e| Error::Cli(entry.name.clone(), e))?;
        let cli = Cli {
            name: entry.name,
            min,
            probe: entry.probe,
        };
        listed.clis.push((cli, entry.roles));
    }
    Ok(listed)
}

/// Parse a standalone `.mcp.json` (with no `.agents/tools.toml`) into servers and host overrides.
pub fn parse_mcp_json(mcp_json: &str) -> Result<Tools, Error> {
    let defined: McpJson = serde_json::from_str(mcp_json)?;
    let mut tools = Tools::default();
    for (name, definition) in defined.servers {
        let shape = || Error::Shape(name.clone());
        let d: Defined = serde_json::from_value(definition.clone()).map_err(|_| shape())?;
        if d.enabled == Some(false) {
            tools.overrides.push(ServerOverride {
                name,
                enabled: Some(false),
                tools: None,
            });
            continue;
        }
        if d.kind.is_none() && d.command.is_none() && d.url.is_none() && d.tools.is_some() {
            tools.overrides.push(ServerOverride {
                name,
                enabled: d.enabled,
                tools: d.tools,
            });
            continue;
        }
        let source = source(&name, &definition)?;
        tools.servers.push(Server {
            name,
            source,
            tools: d.tools,
            keys: None,
        });
    }
    Ok(tools)
}

fn reference(value: &str) -> Option<Ref> {
    match value.split_once(':') {
        Some(("secret", name)) if !name.is_empty() => Some(Ref::Secret(name.to_owned())),
        Some(("env", name)) if !name.is_empty() => Some(Ref::Env(name.to_owned())),
        _ => None,
    }
}

#[derive(Deserialize)]
struct Defined {
    #[serde(rename = "type")]
    kind: Option<String>,
    command: Option<String>,
    #[serde(default)]
    args: Vec<String>,
    #[serde(default)]
    env: BTreeMap<String, String>,
    url: Option<String>,
    #[serde(default)]
    headers: BTreeMap<String, String>,
    enabled: Option<bool>,
    tools: Option<Vec<String>>,
}

fn source(name: &str, definition: &Value) -> Result<Source, Error> {
    let shape = || Error::Shape(name.to_owned());
    let d: Defined = serde_json::from_value(definition.clone()).map_err(|_| shape())?;
    let refs = |pairs: BTreeMap<String, String>| -> Result<Refs, Error> {
        let one = |(key, value): (String, String)| Ok((key.clone(), plain(name, key, value)?));
        pairs.into_iter().map(one).collect()
    };
    let source = match (d.kind.as_deref(), d.command, d.url) {
        (None | Some("stdio"), Some(command), None) => Source::Stdio {
            command,
            args: d.args,
            env: refs(d.env)?,
        },
        (Some("http"), None, Some(url)) => Source::Http {
            url,
            headers: refs(d.headers)?,
        },
        (Some("sse"), None, Some(url)) => Source::Sse {
            url,
            headers: refs(d.headers)?,
        },
        _ => return Err(shape()),
    };
    if let Some(key) = source.credential() {
        let server = name.to_owned();
        return Err(Error::Credential { server, key });
    }
    Ok(source)
}

fn plain(server: &str, key: String, value: String) -> Result<Ref, Error> {
    let inner = (value.strip_prefix("${")).and_then(|v| v.strip_suffix('}'));
    if let Some(var) = inner.filter(|v| !v.is_empty() && !v.contains(['$', '{', '}'])) {
        return Ok(Ref::Env(var.to_owned()));
    }
    let server = server.to_owned();
    if value.contains("${") {
        return Err(Error::Partial { server, key });
    }
    if looks_like_a_key(&value) {
        return Err(Error::Token { server, key });
    }
    Ok(Ref::Plain(value))
}

/// Whether `value` looks like an API key or bearer token that should be stored as a secret or env ref.
#[must_use]
pub fn looks_like_a_key(value: &str) -> bool {
    let word = value.strip_prefix("Bearer ").unwrap_or(value);
    let wordlike = word
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'));
    let mixed =
        word.chars().any(|c| c.is_ascii_digit()) && word.chars().any(|c| c.is_ascii_alphabetic());
    wordlike && mixed && word.len() >= 24
}
