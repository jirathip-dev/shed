use std::fmt::Write as _;

use clap::{Subcommand, ValueEnum};
use shed_client::Calls as _;
use shed_server::proto::{Slot, Slots};
use shed_server::runner::{self, ExitCode};

use crate::cx::{Cx, On};
use crate::out;

const LATE_FAIL: u8 = 75;

#[derive(clap::Args)]
pub struct Args {
    #[command(subcommand)]
    action: Action,
}

#[derive(Clone, Copy, ValueEnum)]
enum Late {
    Run,
    Fail,
}

#[derive(Subcommand)]
enum Action {
    Run {
        kind: String,
        #[arg(long, value_name = "WAIT", value_parser = crate::args::secs, default_value = "30m")]
        wait: u64,
        #[arg(long, value_enum, default_value = "run")]
        late: Late,
        #[arg(long, value_name = "NAME")]
        holder: Option<String>,
        #[arg(last = true, required = true)]
        cmd: Vec<String>,
    },
    Ls,
}

pub fn on(args: &Args) -> On {
    match args.action {
        Action::Run { .. } => On::No,
        Action::Ls => On::Link,
    }
}

fn table(slots: &Slots) -> String {
    let kinds: Vec<String> = slots.kinds.iter().map(|(k, n)| format!("{k}={n}")).collect();
    let mut out = format!("max {}  kinds {}\n", slots.max, kinds.join(","));
    out.push_str("KIND  HOLDER  STATE  SINCE  CMD\n");
    for t in &slots.line {
        let state = if t.running { "running" } else { "waiting" };
        let (kind, holder, since, cmd) = (&t.kind, &t.holder, t.since, &t.cmd);
        writeln!(out, "{kind}  {holder}  {state}  {since}  {cmd}").ok();
    }
    out
}

pub fn run(cx: &Cx<'_>, args: Args) -> anyhow::Result<ExitCode> {
    let Action::Run {
        kind,
        wait,
        late,
        holder,
        cmd,
    } = args.action
    else {
        let slots = cx.server.connect(None)?.slots(cx.server.machine().as_deref())?;
        cx.print(&slots, || table(&slots))?;
        return Ok(ExitCode::SUCCESS);
    };
    let mut conn = cx.server.connect(None)?;
    let slot = Slot {
        kind,
        holder: holder.unwrap_or_else(|| format!("pid {}", runner::pid())),
        cmd: cmd.join(" "),
        wait_s: wait,
    };
    let taken = conn.take_slot(&slot)?;
    if !taken.admitted {
        out::err(format_args!(
            "no {} slot within {} s",
            slot.kind, taken.waited_s
        ));
        if matches!(late, Late::Fail) {
            return Ok(ExitCode::from(LATE_FAIL));
        }
    }
    let code = runner::child(&cmd)?;
    drop(conn);
    Ok(ExitCode::from(u8::try_from(code).unwrap_or(1)))
}
