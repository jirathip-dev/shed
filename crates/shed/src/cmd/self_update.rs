use std::fs;
use std::io::IsTerminal as _;

use anyhow::Context as _;
use serde_json::json;
use shed_client::Conn;
use shed_server::clock;
use shed_server::proto::BUILD;
use shed_server::runner::ExitCode;

use crate::cx::{Cx, On};
use crate::update::{Unreachable, last, pass};

pub const ON: On = On::No;

#[derive(clap::Args)]
pub struct Args {
    #[command(flatten)]
    pass: Pass,
    #[arg(long, conflicts_with = "resume")]
    pause: bool,
    #[arg(long)]
    resume: bool,
}

#[derive(clap::Args)]
struct Pass {
    #[arg(long, conflicts_with_all = ["pause", "resume"])]
    dry_run: bool,
    #[arg(long, conflicts_with_all = ["pause", "resume"])]
    force: bool,
}

pub fn run(
    cx: &Cx<'_>,
    Args {
        pass: Pass { dry_run, force },
        pause,
        resume,
    }: Args,
) -> anyhow::Result<ExitCode> {
    let paths = cx.paths;
    let dir = paths.state.with_file_name("update");
    fs::create_dir_all(&dir).with_context(|| dir.display().to_string())?;
    let marker = dir.join("paused");
    if pause {
        fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&marker)?;
        crate::out::line("paused");
        return Ok(ExitCode::SUCCESS);
    } else if resume {
        fs::remove_file(&marker).ok();
        crate::out::line("resumed");
        return Ok(ExitCode::SUCCESS);
    }
    let lock = fs::File::create(dir.join("lock"))?;
    if lock.try_lock().is_err() {
        crate::out::line("another self-update pass runs");
        return Ok(ExitCode::SUCCESS);
    }
    let exe = std::env::current_exe().and_then(fs::canonicalize);
    let exe = exe.context("this binary's path")?;
    let dry = dry_run;
    if dry {
        let serve = Conn::connect(&paths.socket).map(|c| c.server().build.clone());
        let serve = serve.unwrap_or_else(|_| "not running".to_owned());
        crate::out::line(format_args!("current  {BUILD}, serve {serve}"));
    }
    let (ok, line, unreachable) = match pass(paths, &dir, &exe, dry, force) {
        Ok(line) => (true, line, None),
        Err(e) if e.is::<Unreachable>() => (false, format!("unreachable: {e}"), Some(e)),
        Err(e) => (false, format!("rejected: {e:#}; the live binary stays"), None),
    };
    let new = dry || std::io::stdout().is_terminal() || last(paths).is_none_or(|why| why != line);
    if unreachable.is_none() && new {
        crate::out::line(&line);
    }
    if !dry {
        let status = json!({"at": clock::unix_now(), "current": BUILD, "ok": ok, "why": line});
        fs::write(dir.join("status.json"), status.to_string())?;
    }
    if let Some(e) = unreachable {
        return Err(e);
    }
    Ok(if ok {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    })
}
