use std::fmt::Write as _;
use std::path::PathBuf;

use anyhow::Context as _;
use clap::Subcommand;
use shed_client::Calls as _;
use shed_server::proto::{CheckParams, CheckReply, Tools, Via};
use shed_server::runner::ExitCode;

use crate::cx::{Cx, On};

pub const ON: On = On::No;

#[derive(clap::Args)]
pub struct Args {
    #[command(subcommand)]
    action: Action,
}

#[derive(Subcommand)]
enum Action {
    Check {
        #[arg(long, value_name = "ID")]
        agent: String,
        #[arg(long, value_name = "DIR")]
        cwd: Option<PathBuf>,
        #[arg(long)]
        no_default_mcp: bool,
        #[arg(long, conflicts_with = "no_default_mcp")]
        trust_project: bool,
        file: Option<PathBuf>,
    },
}

fn said(reply: &CheckReply) -> String {
    let mut out = String::new();
    for loaded in &reply.servers {
        let via = match loaded.via {
            Via::Direct => "direct",
            Via::Proxy => "proxy",
        };
        writeln!(out, "server {}: {via}", loaded.name).ok();
    }
    for missing in &reply.missing {
        writeln!(out, "missing {missing}").ok();
    }
    out
}

pub fn run(cx: &Cx<'_>, args: Args) -> anyhow::Result<ExitCode> {
    let Action::Check {
        agent,
        cwd,
        no_default_mcp,
        trust_project,
        file,
    } = args.action;
    let tools: Tools = match &file {
        Some(path) => serde_json::from_slice(&std::fs::read(path)?)
            .with_context(|| format!("{}: not a tools list", path.display()))?,
        None => Tools::default(),
    };
    let here = shed_server::host::cwd().context("current directory")?;
    let cwd = Some(cwd.map_or(here.clone(), |d| here.join(d)));
    let reply = cx.server.connect(None)?.tools_check(&CheckParams {
        agent,
        tools,
        cwd,
        no_default_mcp,
        trust_project,
    })?;
    cx.print(&reply, || said(&reply))?;
    Ok(if reply.missing.is_empty() {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    })
}
