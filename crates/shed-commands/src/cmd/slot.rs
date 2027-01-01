use std::fmt::Write as _;

use clap::{Subcommand, ValueEnum};
use shed_client::Calls as _;
use shed_host::proto::{Slot, Slots};
use shed_host::runner;

use crate::cx::{Cx, On, exit};
use crate::out;

const LATE_FAIL: i32 = 75;

#[derive(Clone, Copy, ValueEnum)]
pub enum Late {
    Run,
    Fail,
}

#[derive(Subcommand)]
pub enum Args {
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
    match args {
        Args::Run { .. } => On::No,
        Args::Ls => On::Link,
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

pub fn run(cx: &Cx<'_>, args: Args) -> anyhow::Result<()> {
    let Args::Run {
        kind,
        wait,
        late,
        holder,
        cmd,
    } = args
    else {
        let slots = cx.server.connect(None)?.slots(cx.server.machine().as_deref())?;
        return cx.print(&slots, || table(&slots));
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
            return exit(LATE_FAIL);
        }
    }
    let code = runner::child(&cmd)?;
    drop(conn);
    exit(code)
}
