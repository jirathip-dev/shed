#![forbid(unsafe_code)]

mod file;
mod mask;
mod version;

use std::collections::BTreeMap;
use std::fmt;
use std::path::PathBuf;

#[cfg(feature = "schema")]
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

pub use file::{Error, Listed, Roles, looks_like_a_key, parse, parse_mcp_json};
pub use mask::{arg as masked_arg, url as masked_url};
pub use version::Version;

/// The default secret store scope for host-level MCP registry servers (`shed secret set --scope shed/mcp`).
pub const MCP_SECRET_SCOPE: &str = "shed/mcp";

/// The MCP servers and CLIs one agent start needs, and whose keys `secret:` names.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct Tools {
    /// The MCP servers the agent gets.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub servers: Vec<Server>,
    /// The programs that must be on the host's PATH.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub clis: Vec<Cli>,
    /// The scope of shed's secret store that `secret:` names are read from (`drover/app`, `cooee`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub keys: Option<String>,
    /// Per-server overrides applied to inherited servers (disable a server or narrow its `tools` allowlist).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub overrides: Vec<ServerOverride>,
}

/// An override applied to an inherited MCP server (disable it or narrow its allowed tools).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct ServerOverride {
    /// The inherited server's name.
    pub name: String,
    /// Set to `false` to disable this server for this project or run.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub enabled: Option<bool>,
    /// Narrow the server's allowed tools; intersects with any parent allowlist.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tools: Option<Vec<String>>,
}

/// One MCP server: its name, where it runs and which of its tools the agent may see and call.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
pub struct Server {
    /// The server's name, as the agent sees it.
    pub name: String,
    /// How it is reached.
    #[serde(flatten)]
    pub source: Source,
    /// The tools the agent may see and call; absent: all.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tools: Option<Vec<String>>,
    /// The secret store scope for this server's `secret:` refs; absent: the tools list's `keys`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub keys: Option<String>,
}

/// How an MCP server is reached.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
#[cfg_attr(feature = "schema", schemars(rename = "ToolSource"))]
#[serde(tag = "type", rename_all = "lowercase")]
pub enum Source {
    /// A program speaking MCP on its stdin and stdout.
    Stdio {
        /// The program.
        command: String,
        /// Its arguments.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        args: Vec<String>,
        /// Its variables.
        #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
        env: Refs,
    },
    /// A streamable HTTP endpoint.
    Http {
        /// Its URL.
        url: String,
        /// The headers of each request.
        #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
        headers: Refs,
    },
    /// A server-sent events endpoint.
    Sse {
        /// Its URL.
        url: String,
        /// The headers of each request.
        #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
        headers: Refs,
    },
}

/// Variables or headers by name, each a reference or a plain value.
pub type Refs = BTreeMap<String, Ref>;

/// A value: a key named in shed's store or the server's environment, or plain text.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
#[serde(rename_all = "lowercase")]
pub enum Ref {
    /// A secret of the `keys` scope in shed's store, by name.
    Secret(String),
    /// A variable of shed's own environment, by name.
    Env(String),
    /// The value itself; never a key.
    Plain(String),
}

impl fmt::Debug for Ref {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Secret(name) => write!(f, "secret:{name}"),
            Self::Env(name) => write!(f, "env:{name}"),
            Self::Plain(_) => f.write_str("***"),
        }
    }
}

impl Source {
    /// The variables or headers of the server.
    #[must_use]
    pub fn refs(&self) -> &Refs {
        match self {
            Self::Stdio { env, .. } => env,
            Self::Http { headers, .. } | Self::Sse { headers, .. } => headers,
        }
    }

    /// The variables or headers of the server, to change.
    pub fn refs_mut(&mut self) -> &mut Refs {
        match self {
            Self::Stdio { env, .. } => env,
            Self::Http { headers, .. } | Self::Sse { headers, .. } => headers,
        }
    }

    /// A copy with what looks like a key outside its variables or headers (a URL's `user:pass@`, a key-like query
    /// value or argument) replaced by `***`.
    #[must_use]
    pub fn masked(&self) -> Self {
        match self {
            Self::Stdio { command, args, env } => Self::Stdio {
                command: command.clone(),
                args: args.iter().map(|a| mask::arg(a)).collect(),
                env: env.clone(),
            },
            Self::Http { url, headers } => Self::Http {
                url: mask::url(url),
                headers: headers.clone(),
            },
            Self::Sse { url, headers } => Self::Sse {
                url: mask::url(url),
                headers: headers.clone(),
            },
        }
    }

    /// Why its endpoint cannot be used, if it cannot: a URL that is not `http://` or `https://` or holds whitespace
    /// or a control character, a header name that is not an HTTP token, or a header value with a control character.
    #[must_use]
    pub fn bad_endpoint(&self) -> Option<String> {
        let (Self::Http { url, headers } | Self::Sse { url, headers }) = self else {
            return None;
        };
        let scheme = url.starts_with("http://") || url.starts_with("https://");
        if !scheme || url.chars().any(|c| c.is_control() || c.is_whitespace()) {
            return Some(format!("url {url:?} is not an http:// or https:// URL"));
        }
        let token = |c: char| c.is_ascii_alphanumeric() || "!#$%&'*+-.^_`|~".contains(c);
        for (name, value) in headers {
            if name.is_empty() || !name.chars().all(token) {
                return Some(format!("header name {name:?} is not an HTTP token"));
            }
            let text = match value {
                Ref::Plain(text) | Ref::Secret(text) | Ref::Env(text) => text,
            };
            if text.chars().any(char::is_control) {
                return Some(format!("header {name} holds a control character"));
            }
        }
        None
    }

    /// Where it holds what looks like a key outside its variables or headers: `"url"` or `"args"`.
    #[must_use]
    pub fn credential(&self) -> Option<&'static str> {
        match self {
            Self::Stdio { args, .. } => args.iter().any(|a| mask::arg(a) != *a).then_some("args"),
            Self::Http { url, .. } | Self::Sse { url, .. } => {
                (mask::url(url) != *url).then_some("url")
            }
        }
    }
}

impl Server {
    /// Whether it names a key (`secret:` or `env:`), which only shed's proxy may hold.
    #[must_use]
    pub fn has_keys(&self) -> bool {
        (self.source.refs().values()).any(|r| !matches!(r, Ref::Plain(_)))
    }

    /// Whether the agent may see and call `tool`.
    #[must_use]
    pub fn allows(&self, tool: &str) -> bool {
        (self.tools.as_ref()).is_none_or(|allowed| allowed.iter().any(|t| t == tool))
    }
}

/// A program that must be on the host's PATH.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct Cli {
    /// The program's name.
    pub name: String,
    /// The lowest version that will do.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min: Option<Version>,
    /// The command that prints its version; empty: `<name> --version`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub probe: Vec<String>,
}

impl Cli {
    /// The command that prints its version.
    #[must_use]
    pub fn probe(&self) -> Vec<String> {
        if self.probe.is_empty() {
            vec![self.name.clone(), "--version".to_owned()]
        } else {
            self.probe.clone()
        }
    }
}

fn narrow_tools(parent: Option<Vec<String>>, child: Option<Vec<String>>) -> Option<Vec<String>> {
    match (parent, child) {
        (None, child) => child,
        (Some(parent), None) => Some(parent),
        (Some(parent), Some(child)) => Some(
            parent
                .into_iter()
                .filter(|t| child.iter().any(|c| c == t))
                .collect(),
        ),
    }
}

/// Merge a higher-precedence `layer` over `base` (host -> project -> per-run).
///
/// Each server preserves its secret scope (`server.keys` or its layer's `keys`), so the
/// merged list's `keys` is cleared: a server with no `keys` reads the unscoped store.
/// Overrides in `layer` can disable inherited servers (`enabled: false`) or narrow
/// their `tools` allowlist (intersecting with any parent allowlist, never widening).
/// Redefining an inherited server by name also preserves and narrows its parent allowlist.
#[must_use]
pub fn merge(mut base: Tools, layer: Tools) -> Tools {
    for server in &mut base.servers {
        if server.keys.is_none() {
            server.keys.clone_from(&base.keys);
        }
    }
    let parent_tools: BTreeMap<String, Vec<String>> = base
        .servers
        .iter()
        .filter_map(|s| s.tools.as_ref().map(|t| (s.name.clone(), t.clone())))
        .collect();
    for ov in layer.overrides {
        if ov.enabled == Some(false) {
            base.servers.retain(|s| s.name != ov.name);
        } else if let Some(narrow) = ov.tools
            && let Some(server) = base.servers.iter_mut().find(|s| s.name == ov.name)
        {
            server.tools = narrow_tools(server.tools.take(), Some(narrow));
        }
    }
    for mut server in layer.servers {
        if server.keys.is_none() {
            server.keys.clone_from(&layer.keys);
        }
        if let Some(existing) = base.servers.iter_mut().find(|s| s.name == server.name) {
            server.tools = narrow_tools(existing.tools.take(), server.tools);
            *existing = server;
        } else {
            if let Some(parent) = parent_tools.get(&server.name) {
                server.tools = narrow_tools(Some(parent.clone()), server.tools);
            }
            base.servers.push(server);
        }
    }
    for cli in layer.clis {
        if let Some(existing) = base.clis.iter_mut().find(|c| c.name == cli.name) {
            *existing = cli;
        } else {
            base.clis.push(cli);
        }
    }
    base.keys = None;
    base.overrides.clear();
    base
}

/// `tools.check` params: could `agent` start with `tools` on this host.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct CheckParams {
    /// The agent's id, as `run`'s `acp` takes it.
    pub agent: String,
    /// The per-run servers, CLIs and overrides; empty checks host and project layers alone.
    #[serde(default)]
    pub tools: Tools,
    /// Working directory for resolving project-layer `.agents/tools.toml` and `.mcp.json`; absent skips the project layer.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cwd: Option<PathBuf>,
    /// Skip host-level default MCP servers and project-layer files, checking only `tools`.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub no_default_mcp: bool,
    /// Trust the project layer in `cwd`: its servers may read shed's secrets or environment and its CLI floors are probed.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub trust_project: bool,
}

/// `tools.check`'s answer.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
pub struct CheckReply {
    /// Each server the agent would get, and how.
    pub servers: Vec<Loaded>,
    /// What stops the start; empty: a `run` with these tools would start.
    pub missing: Vec<Missing>,
    /// The agent's own config text, for a caller that starts the agent itself; none while something is missing.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub config: Option<AgentConfig>,
}

/// A server the agent would get.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
pub struct Loaded {
    /// The server's name.
    pub name: String,
    /// Whether the agent takes it as it is or through shed's proxy.
    pub via: Via,
}

/// How the agent reaches a server.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
#[serde(rename_all = "lowercase")]
pub enum Via {
    /// As it is.
    Direct,
    /// Through `shed mcp proxy`, which holds its keys and filters its tools.
    Proxy,
}

/// The agent's own form of its servers: a proxied server is a `shed mcp proxy {terminal} <server>` command.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
pub struct AgentConfig {
    /// The text the agent reads.
    pub text: String,
}

/// A server or CLI the start would lack.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
pub struct Missing {
    /// A server or a CLI.
    pub kind: Kind,
    /// Its name.
    pub name: String,
    /// Why.
    pub why: Why,
}

/// What is missing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
#[cfg_attr(feature = "schema", schemars(rename = "ToolKind"))]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    /// An MCP server.
    Server,
    /// A program on PATH.
    Cli,
}

/// Why a server or CLI is missing.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
#[serde(tag = "code", rename_all = "snake_case")]
pub enum Why {
    /// The agent's record says it loads no MCP servers.
    AgentTakesNone,
    /// A stdio server's program is not on PATH.
    NoCommand,
    /// A `secret:` or `env:` name with nothing behind it.
    NoKey {
        /// The reference, `secret:NAME` or `env:NAME`.
        key: String,
    },
    /// The CLI is not on PATH.
    NotOnPath,
    /// The CLI is older than its floor.
    TooOld {
        /// The version it printed.
        found: String,
        /// The floor.
        min: String,
    },
    /// The CLI's probe failed or printed no version.
    ProbeFailed {
        /// Its exit code; -1: killed or no number.
        exit: i32,
    },
}

impl fmt::Display for Missing {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let kind = match self.kind {
            Kind::Server => "server",
            Kind::Cli => "cli",
        };
        write!(f, "{kind} {}: ", self.name)?;
        match &self.why {
            Why::AgentTakesNone => f.write_str("the agent loads no MCP servers"),
            Why::NoCommand => f.write_str("its command is not on PATH"),
            Why::NoKey { key } => write!(f, "nothing behind {key}"),
            Why::NotOnPath => f.write_str("not on PATH"),
            Why::TooOld { found, min } => write!(f, "{found} is under {min}"),
            Why::ProbeFailed { exit } => write!(f, "its version probe failed (exit {exit})"),
        }
    }
}
