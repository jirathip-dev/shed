mod host;
mod keys;
pub mod proxy;
pub(crate) mod registry;
pub(crate) mod resolve;
#[cfg(test)]
pub(crate) mod tests;
mod upstream;

use std::path::{Path, PathBuf};

use serde_json::{Value, json};
use shed_proto::tools::{Kind, Source};
use shed_proto::{Capabilities, Cli, Loaded, Missing, Provider, Ref, Server, Tools, Via, Why};

pub(crate) use host::{Host, Look};
pub(crate) use keys::resolved;

pub(crate) struct Planned {
    pub(crate) servers: Vec<(Server, Via)>,
    pub(crate) missing: Vec<Missing>,
}

impl Planned {
    pub(crate) fn loaded(&self) -> Vec<Loaded> {
        let one = |(s, via): &(Server, Via)| Loaded {
            name: s.name.clone(),
            via: *via,
        };
        self.servers.iter().map(one).collect()
    }

    pub(crate) fn refusal(&self) -> String {
        let lines: Vec<String> = self.missing.iter().map(ToString::to_string).collect();
        lines.join("; ")
    }
}

pub(crate) fn plan(tools: &Tools, can: Capabilities, look: &impl Look) -> Planned {
    let mut planned = Planned {
        servers: Vec::new(),
        missing: Vec::new(),
    };
    for server in &tools.servers {
        match via(server, tools.keys.as_deref(), can, look) {
            Ok(via) => planned.servers.push((server.clone(), via)),
            Err(why) => planned.missing.push(Missing {
                kind: Kind::Server,
                name: server.name.clone(),
                why,
            }),
        }
    }
    let gone = |c: &&Cli| !look.program(&c.name);
    for cli in tools.clis.iter().filter(gone) {
        planned.missing.push(Missing {
            kind: Kind::Cli,
            name: cli.name.clone(),
            why: Why::NotOnPath,
        });
    }
    planned
}

fn via(
    server: &Server,
    fallback_scope: Option<&str>,
    can: Capabilities,
    look: &impl Look,
) -> Result<Via, Why> {
    if can.mcp == Some(false) {
        return Err(Why::AgentTakesNone);
    }
    let scope = server.keys.as_deref().or(fallback_scope);
    for key in server.source.refs().values() {
        let (found, key) = match key {
            Ref::Secret(name) => (look.secret(scope, name), format!("secret:{name}")),
            Ref::Env(name) => (look.env(name), format!("env:{name}")),
            Ref::Plain(_) => continue,
        };
        if !found {
            return Err(Why::NoKey { key });
        }
    }
    let takes = match &server.source {
        Source::Stdio { command, .. } if !look.program(command) => return Err(Why::NoCommand),
        Source::Stdio { .. } => true,
        Source::Http { .. } => can.mcp_http == Some(true),
        Source::Sse { .. } => can.mcp_sse == Some(true),
    };
    let held = server.tools.is_some() || server.has_keys();
    Ok(if takes && !held {
        Via::Direct
    } else {
        Via::Proxy
    })
}

pub(crate) fn handshake(state: &Path, agent: &str) -> Option<PathBuf> {
    let file = state
        .with_file_name("handshakes")
        .join(format!("{agent}.json"));
    crate::agents::safe(agent).then_some(file)
}

pub(crate) fn seen(file: &Path, http: bool, sse: bool) {
    let can = Capabilities {
        mcp_http: Some(http),
        mcp_sse: Some(sse),
        ..Capabilities::default()
    };
    let tmp = file.with_extension("json.tmp");
    let saved = (file.parent().map_or(Ok(()), std::fs::create_dir_all))
        .and_then(|()| std::fs::write(&tmp, serde_json::to_vec(&can).unwrap_or_default()))
        .and_then(|()| std::fs::rename(&tmp, file));
    if saved.is_err() {
        std::fs::remove_file(&tmp).ok();
    }
}

pub(crate) fn can(record: &Provider, state: &Path) -> Capabilities {
    let read = handshake(state, &record.id).and_then(|f| std::fs::read(f).ok());
    let seen: Option<Capabilities> = read.and_then(|b| serde_json::from_slice(&b).ok());
    seen.unwrap_or_default().over(record.capabilities)
}

pub(crate) struct Proxied<'a> {
    pub(crate) exe: &'a str,
    pub(crate) socket: &'a str,
    pub(crate) terminal: &'a str,
}

pub(crate) fn acp(servers: &[(Server, Via)], proxied: &Proxied<'_>) -> Vec<Value> {
    let pairs = |refs: &shed_proto::Refs| -> Vec<Value> {
        let plain = |(k, v): (&String, &Ref)| match v {
            Ref::Plain(value) => Some(json!({"name": k, "value": value})),
            Ref::Secret(_) | Ref::Env(_) => None,
        };
        refs.iter().filter_map(plain).collect()
    };
    let one = |(server, via): &(Server, Via)| match (via, &server.source) {
        (Via::Proxy, _) => json!({
            "name": server.name,
            "command": proxied.exe,
            "args": ["mcp", "proxy", proxied.terminal, server.name],
            "env": [{"name": "SHED_SOCKET", "value": proxied.socket}],
        }),
        (Via::Direct, Source::Stdio { command, args, env }) => {
            json!({"name": server.name, "command": command, "args": args, "env": pairs(env)})
        }
        (Via::Direct, Source::Http { url, headers }) => {
            json!({"type": "http", "name": server.name, "url": url, "headers": pairs(headers)})
        }
        (Via::Direct, Source::Sse { url, headers }) => {
            json!({"type": "sse", "name": server.name, "url": url, "headers": pairs(headers)})
        }
    };
    servers.iter().map(one).collect()
}

pub(crate) fn config(record: &Provider, servers: &[Value]) -> String {
    let stream =
        (record.stream.as_ref()).filter(|_| record.driver == shed_proto::DriverKind::Stream);
    match stream.and_then(|s| crate::providers::wire(&s.wire)) {
        Some(wire) => wire.mcp(servers),
        None => Value::from(servers.to_vec()).to_string(),
    }
}
