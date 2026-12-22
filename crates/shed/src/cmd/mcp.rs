use std::collections::BTreeMap;
use std::fmt::Write as _;

use anyhow::bail;
use clap::Subcommand;
use serde_json::json;
use shed_client::Calls as _;
use shed_server::proto::tools::Source;
use shed_server::proto::{McpServerEntry, McpServerInfo, Ref};
use shed_server::runner::ExitCode;

use crate::args::label;
use crate::cx::{Cx, On};

pub const ON: On = On::No;

#[derive(Clone, Copy)]
enum Transport {
    Stdio,
    Http,
    Sse,
}

fn transport(value: &str) -> Result<Transport, String> {
    match value {
        "stdio" => Ok(Transport::Stdio),
        "http" => Ok(Transport::Http),
        "sse" => Ok(Transport::Sse),
        other => Err(format!("unknown mcp transport {other:?}: use stdio, http or sse")),
    }
}

#[derive(clap::Args)]
pub struct Args {
    #[command(subcommand)]
    action: Action,
}

#[derive(Subcommand)]
enum Action {
    Ls,
    Add {
        name: String,
        #[arg(long = "type", value_name = "KIND", value_parser = transport)]
        kind: Option<Transport>,
        #[arg(long, value_name = "URL")]
        url: Option<String>,
        #[arg(long = "header", value_name = "K=V", value_parser = label)]
        headers: Vec<(String, String)>,
        #[arg(long = "env", value_name = "K=V", value_parser = label)]
        env: Vec<(String, String)>,
        #[arg(long = "tool", value_name = "NAME")]
        tools: Vec<String>,
        #[arg(long, value_name = "SCOPE")]
        scope: Option<String>,
        #[arg(long)]
        disabled: bool,
        #[arg(last = true)]
        cmd: Vec<String>,
    },
    Enable {
        name: String,
    },
    Disable {
        name: String,
    },
    Rm {
        name: String,
    },
    #[command(hide = true)]
    Proxy {
        terminal: String,
        server: String,
    },
}

fn parse_ref(value: String) -> Ref {
    if let Some(name) = value.strip_prefix("secret:") {
        Ref::Secret(name.to_owned())
    } else if let Some(name) = value.strip_prefix("env:") {
        Ref::Env(name.to_owned())
    } else if let Some(plain) = value.strip_prefix("plain:") {
        Ref::Plain(plain.to_owned())
    } else {
        Ref::Plain(value)
    }
}

fn parse_refs(pairs: Vec<(String, String)>) -> BTreeMap<String, Ref> {
    pairs
        .into_iter()
        .map(|(k, v)| (k, parse_ref(v)))
        .collect()
}

fn build_source(
    kind: Option<Transport>,
    url: Option<String>,
    headers: Vec<(String, String)>,
    env: Vec<(String, String)>,
    mut cmd: Vec<String>,
) -> anyhow::Result<Source> {
    let resolved = match kind {
        Some(t) => t,
        None if url.is_some() => Transport::Http,
        None if !cmd.is_empty() => Transport::Stdio,
        None => bail!("pass --url for http/sse or -- <command>... for stdio"),
    };
    match resolved {
        Transport::Stdio => {
            if url.is_some() || !headers.is_empty() {
                bail!("stdio servers take -- <command>... and --env, not --url or --header");
            }
            if cmd.is_empty() {
                bail!("stdio server needs -- <command>...");
            }
            let command = cmd.remove(0);
            Ok(Source::Stdio {
                command,
                args: cmd,
                env: parse_refs(env),
            })
        }
        Transport::Http => {
            if !cmd.is_empty() || !env.is_empty() {
                bail!("http/sse servers take --url and --header, not -- <command>... or --env");
            }
            let Some(url) = url else {
                bail!("http/sse server needs --url");
            };
            Ok(Source::Http {
                url,
                headers: parse_refs(headers),
            })
        }
        Transport::Sse => {
            if !cmd.is_empty() || !env.is_empty() {
                bail!("http/sse servers take --url and --header, not -- <command>... or --env");
            }
            let Some(url) = url else {
                bail!("http/sse server needs --url");
            };
            Ok(Source::Sse {
                url,
                headers: parse_refs(headers),
            })
        }
    }
}

fn source_summary(source: &Source) -> (&'static str, String) {
    match source {
        Source::Stdio { command, args, .. } => {
            let target = if args.is_empty() {
                command.clone()
            } else {
                format!("{command} {}", args.join(" "))
            };
            ("stdio", target)
        }
        Source::Http { url, .. } => ("http", url.clone()),
        Source::Sse { url, .. } => ("sse", url.clone()),
    }
}

fn secrets_summary(info: &McpServerInfo) -> String {
    if info.secrets.is_empty() {
        return "-".to_owned();
    }
    let parts: Vec<String> = info
        .secrets
        .iter()
        .map(|(name, ok)| format!("{name}({})", if *ok { "ok" } else { "missing" }))
        .collect();
    parts.join(",")
}

fn table(list: &[McpServerInfo]) -> String {
    let mut out = String::from("NAME  TYPE  STATE  TARGET  SECRETS\n");
    for item in list {
        let (kind, target) = source_summary(&item.source);
        let state = if item.enabled { "enabled" } else { "disabled" };
        let secrets = secrets_summary(item);
        writeln!(out, "{}  {kind}  {state}  {target}  {secrets}", item.name).ok();
    }
    out
}

pub fn run(cx: &Cx<'_>, args: Args) -> anyhow::Result<ExitCode> {
    match args.action {
        Action::Proxy { terminal, server } => {
            let server = cx
                .server
                .connect(Some(false))?
                .tools_proxy(&terminal, &server)?;
            shed_server::tools::proxy::run(server).map_err(anyhow::Error::msg)?;
        }
        Action::Ls => {
            let list = cx.server.connect(None)?.mcp_list()?;
            cx.print(&list, || table(&list))?;
        }
        Action::Add {
            name,
            kind,
            url,
            headers,
            env,
            tools,
            scope,
            disabled,
            cmd,
        } => {
            let source = build_source(kind, url, headers, env, cmd)?;
            let entry = McpServerEntry {
                name,
                source,
                tools: (!tools.is_empty()).then_some(tools),
                keys: scope,
                enabled: !disabled,
            };
            let saved = cx.server.connect(None)?.mcp_set(&entry)?;
            cx.print(&saved, || format!("{} saved\n", saved.name))?;
        }
        Action::Enable { name } => {
            let saved = cx.server.connect(None)?.mcp_enable(&name, true)?;
            cx.print(&saved, || format!("{} enabled\n", saved.name))?;
        }
        Action::Disable { name } => {
            let saved = cx.server.connect(None)?.mcp_enable(&name, false)?;
            cx.print(&saved, || format!("{} disabled\n", saved.name))?;
        }
        Action::Rm { name } => {
            cx.server.connect(None)?.mcp_remove(&name)?;
            cx.print(&json!({"name": name}), || format!("{name} removed\n"))?;
        }
    }
    Ok(ExitCode::SUCCESS)
}
