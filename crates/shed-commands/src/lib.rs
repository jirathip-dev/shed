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
    include!("../generated/cmd.rs");
}

use std::ffi::OsString;
use std::path::PathBuf;

use clap::Parser;
use shed_host::Paths;
use shed_host::runner::ExitCode;

use crate::cx::{Cx, Exit, Server};
pub use crate::cx::{Serve, Serving, serve_args};
pub use crate::service::doctor;

#[derive(Parser)]
#[command(name = "shed", version = shed_host::proto::long_version())]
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
pub fn main(serve: Serve) -> ExitCode {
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
    done(cli, serve)
}

/// The `shed` command on `args`, in this thread's [`shed_host::host::Host`]: its exit code, stdout and stderr.
pub fn call<A: Into<OsString> + Clone>(
    serve: Serve,
    args: impl IntoIterator<Item = A>,
    stdin: Vec<u8>,
) -> (ExitCode, Vec<u8>, Vec<u8>) {
    out::caught(stdin, || {
        let args = args.into_iter().map(Into::into);
        match Cli::try_parse_from([OsString::from("shed")].into_iter().chain(args)) {
            Ok(cli) => done(cli, serve),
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

fn done(cli: Cli, serve: Serve) -> ExitCode {
    let Err(e) = run(cli, serve) else {
        return ExitCode::SUCCESS;
    };
    if let Some(Exit(code)) = e.downcast_ref() {
        return ExitCode::from(*code);
    }
    out::err(format_args!("shed: {e:#}"));
    ExitCode::FAILURE
}

fn run(cli: Cli, serve: Serve) -> anyhow::Result<()> {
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
        serve,
    };
    cmd::run(&cx, cli.command)
}
