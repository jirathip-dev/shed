use std::path::{Path, PathBuf};

use anyhow::Context as _;
use shed_commands::{Serve, Serving, doctor, serve_args};
use shed_server::Hooks;
use shed_server::handover::{self, Restart};

pub const SERVE: Serve = Serve {
    run,
    preflight: |paths| Ok(handover::preflight(paths)?),
};

pub const HOOKS: Hooks = Hooks {
    doctor: |paths| doctor(paths).map_err(|e| format!("{e:#}")),
    close: shed_lane::close,
    config: shed_lane::config,
};

pub fn restart(exe: PathBuf, dir: Option<&Path>, sample: f64) -> Restart {
    Restart {
        exe,
        inherit: [serve_args(dir, Some(sample)), vec!["--inherit".into()]].concat(),
        preflight: [serve_args(dir, None), vec!["--preflight".into()]].concat(),
    }
}

fn run(asked: &Serving<'_>) -> anyhow::Result<()> {
    let again = restart(shed_host::host::exe()?, asked.dir, asked.sample);
    let status = shed_host::config::status_port(asked.dir.is_none());
    let (every, inherit) = (asked.every, asked.inherit);
    shed_server::serve(asked.paths, every, inherit, again, HOOKS, status).context("shed serve")
}
