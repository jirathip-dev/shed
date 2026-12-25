use std::fmt::Write as _;
use std::path::PathBuf;

use clap::Subcommand;
use serde::Serialize;
use serde_json::{Value, json};
use shed_client::Calls as _;
use shed_host::clock;
use shed_host::proto::flow::Machine;
use shed_host::proto::{MachineInfo, MachineParams, MachineStats, Method, StatsParams};
use shed_host::runner::ExitCode;

use crate::cx::{Cx, On};

#[derive(clap::Args)]
pub struct Args {
    #[command(subcommand)]
    command: Action,
}

#[derive(Subcommand)]
enum Action {
    Add {
        name: String,
        target: String,
        #[arg(long, value_name = "FILE", help = "An ssh config file for this machine, in place of your own: an absolute path")]
        ssh_config: Option<PathBuf>,
    },
    Ls,
    Rm {
        name: String,
    },
    Stats {
        #[arg(long, value_name = "T")]
        since: Option<u64>,
    },
}

pub fn on(args: &Args) -> On {
    match args.command {
        Action::Stats { .. } => On::Ssh,
        _ => On::No,
    }
}

pub fn run(cx: &Cx<'_>, args: Args) -> anyhow::Result<ExitCode> {
    let server = || crate::cx::connect(cx.paths, cx.dir, Some(true), None);
    match args.command {
        Action::Add {
            name,
            target,
            ssh_config,
        } => {
            let added = MachineParams {
                name,
                target,
                ssh_config,
            };
            let _: Value = server()?.call(Method::MachineAdd, &added)?;
            cx.print(&added, || format!("{} added\n", added.name))
        }
        Action::Ls => {
            let list = server()?.machines()?;
            cx.print(&list, || table(&list, clock::unix_now()))
        }
        Action::Rm { name } => {
            server()?.machine_rm(&name)?;
            cx.print(&json!({"name": name}), || format!("{name} removed\n"))
        }
        Action::Stats { since } => {
            return stats(cx, since);
        }
    }?;
    Ok(ExitCode::SUCCESS)
}

fn target(m: &MachineInfo) -> String {
    let config = m.ssh_config.as_ref();
    config.map_or_else(
        || m.target.clone(),
        |c| format!("{} (-F {})", m.target, c.display()),
    )
}

fn table(list: &[MachineInfo], now: u64) -> String {
    let width = |f: fn(&MachineInfo) -> usize, min: usize| {
        list.iter().map(f).max().unwrap_or(0).max(min)
    };
    let (name, wide) = (width(|m| m.name.len(), 4), width(|m| target(m).len(), 6));
    let mut out = format!(
        "{:<name$}  {:<wide$}  MACHINE      LINK          SINCE  NOTE\n",
        "NAME", "TARGET"
    );
    for m in list {
        let state = wire(m.flow.state);
        let link = m.link.as_ref();
        let link_state = link.map_or_else(|| "-".to_owned(), |l| wire(l.flow.state));
        let note = match m.flow.state {
            Machine::Removed | Machine::KeyChanged => m.by.as_ref().map(|b| format!("by {b}")),
            _ => link.and_then(|l| l.error.clone()),
        };
        let since = crate::out::age(now.saturating_sub(m.flow.since));
        let note = note.unwrap_or_default();
        let row = format!(
            "{:<name$}  {:<wide$}  {state:<11}  {link_state:<12}  {since:<5}  {note}",
            m.name,
            target(m)
        );
        writeln!(out, "{}", row.trim_end()).ok();
    }
    out
}

fn wire(state: impl Serialize) -> String {
    let value = serde_json::to_value(state).unwrap_or_default();
    value.as_str().unwrap_or_default().to_owned()
}

fn stats(cx: &Cx<'_>, since: Option<u64>) -> anyhow::Result<ExitCode> {
    let server = &cx.server;
    let params = StatsParams {
        since,
        machine: server.on.as_ref().map(|m| m.name.clone()),
        ..StatsParams::default()
    };
    let stats: MachineStats = crate::cx::connect(server.paths, None, None, None)?.stats(&params)?;
    let s = &stats.now;
    let terminals: Vec<String> = s
        .terminals
        .iter()
        .map(|(k, n)| format!("{k}={n}"))
        .collect();
    cx.print(&stats, || {
        let (load, mem, swap, disk) = (
            s.load_per_cpu,
            s.mem_pressure_pct,
            s.swap_used_mb,
            s.disk_free_mb,
        );
        let terminals = terminals.join(",");
        format!(
            "load/cpu {load:.2}  memory {mem}%  swap {swap}M  disk free {disk}M  cpus {}  up {}s  terminals {terminals}\n",
            s.cpus, s.uptime_s
        )
    })?;
    Ok(ExitCode::SUCCESS)
}
