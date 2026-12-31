#![forbid(unsafe_code)]

mod account;
mod args;
mod attach;
mod cx;
mod manager;
mod out;
mod service;
mod skill;
mod table;
mod update;
mod watch;

mod cmd {
    include!(concat!(env!("OUT_DIR"), "/cmd.rs"));
}

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use clap::Parser;
use shed_host::Paths;
use shed_host::host::Host;
use shed_host::runner::ExitCode;
use shed_server::guest::Guest;

use crate::cx::{Cx, Exit, Server};

#[derive(Parser)]
#[command(name = "shed", version = shed_host::proto::LONG_VERSION)]
struct Cli {
    #[arg(long, global = true)]
    dir: Option<PathBuf>,
    #[arg(long, global = true)]
    json: bool,
    #[arg(long, global = true, value_name = "MACHINE")]
    on: Option<String>,
    #[command(subcommand)]
    command: cmd::Command,
}

/// The `shed` command on this process's arguments, input and output.
#[must_use]
pub fn main() -> ExitCode {
    shed_host::ops::record_panics();
    let cli = Cli::try_parse().unwrap_or_else(|e| {
        if e.kind() == clap::error::ErrorKind::DisplayVersion {
            out::banner();
        }
        e.exit()
    });
    if let Some(dir) = &cli.dir {
        shed_host::ops::set_crash_log(dir.join("crashes.jsonl"));
    }
    done(cli)
}

/// The `shed` command on `args`, in this thread's [`shed_host::host::Host`]: its exit code, stdout and stderr.
pub fn call<A: Into<OsString> + Clone>(
    args: impl IntoIterator<Item = A>,
    stdin: Vec<u8>,
) -> (ExitCode, Vec<u8>, Vec<u8>) {
    out::caught(stdin, || {
        let args = args.into_iter().map(Into::into);
        match Cli::try_parse_from([OsString::from("shed")].into_iter().chain(args)) {
            Ok(cli) => done(cli),
            Err(e) => {
                let said = e.render();
                if e.use_stderr() {
                    out::err_text(said);
                } else {
                    out::text(said);
                }
                ExitCode::from(u8::try_from(e.exit_code()).unwrap_or(1))
            }
        }
    })
}

/// The [`Guest`] that is `shed --dir DIR serve --sample SECS`, in this thread's host.
pub fn guest(host: Arc<Host>, dir: &Path, sample: f64) -> Result<Guest, shed_host::Error> {
    let every = Duration::from_secs_f64(sample);
    let again = cx::restart(host.exe().to_owned(), Some(dir), sample);
    Guest::start(host, Paths::in_dir(dir), every, again, cx::HOOKS)
}

fn done(cli: Cli) -> ExitCode {
    let Err(e) = run(cli) else {
        return ExitCode::SUCCESS;
    };
    if let Some(Exit(code)) = e.downcast_ref() {
        return ExitCode::from(*code);
    }
    out::err(format_args!("shed: {e:#}"));
    ExitCode::FAILURE
}

fn run(cli: Cli) -> anyhow::Result<()> {
    let paths = match &cli.dir {
        Some(dir) => Paths::in_dir(dir),
        None => Paths::user()?,
    };
    let dir = cli.dir.as_deref();
    let server = Server::new(&paths, dir, cli.on, &cmd::on(&cli.command))?;
    let cx = Cx {
        paths: &paths,
        dir,
        json: cli.json,
        server,
    };
    cmd::run(&cx, cli.command)
}
