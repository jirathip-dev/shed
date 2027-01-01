use std::fmt::Write as _;
use std::path::PathBuf;

use anyhow::Context as _;
use clap::Subcommand;
use shed_client::Calls as _;
use shed_host::proto::{CheckParams, CheckReply, Tools, Via};

use crate::cx::{Cx, On, exit, json_file};

pub const ON: On = On::No;

#[derive(Subcommand)]
pub enum Args {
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

pub fn run(cx: &Cx<'_>, args: Args) -> anyhow::Result<()> {
    let Args::Check {
        agent,
        cwd,
        no_default_mcp,
        trust_project,
        file,
    } = args;
    let tools: Tools = match &file {
        Some(path) => json_file(path, "a tools list")?,
        None => Tools::default(),
    };
    let here = shed_host::host::cwd().context("current directory")?;
    let cwd = Some(cwd.map_or(here.clone(), |d| here.join(d)));
    let reply = cx.server.connect(None)?.tools_check(&CheckParams {
        agent,
        tools,
        cwd,
        no_default_mcp,
        trust_project,
    })?;
    cx.print(&reply, || said(&reply))?;
    exit(i32::from(!reply.missing.is_empty()))
}
