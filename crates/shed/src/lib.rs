#![forbid(unsafe_code)]

mod serve;

use std::ffi::OsString;
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use shed_host::Paths;
use shed_host::host::Host;
use shed_host::proto::set_build;
use shed_host::runner::ExitCode;
use shed_server::guest::Guest;

/// The git commit this binary was built from, or `unknown` outside a git checkout.
pub const BUILD: &str = env!("SHED_BUILD");

/// `<semver> (<sha>)`, as `shed --version` prints it.
pub const LONG_VERSION: &str = concat!(env!("CARGO_PKG_VERSION"), " (", env!("SHED_BUILD"), ")");

/// The `shed` command on this process's arguments, input and output.
#[must_use]
pub fn main() -> ExitCode {
    set_build(BUILD, LONG_VERSION);
    shed_commands::main(serve::SERVE)
}

/// The `shed` command on `args`, in this thread's [`shed_host::host::Host`]: its exit code, stdout and stderr.
pub fn call<A: Into<OsString> + Clone>(
    args: impl IntoIterator<Item = A>,
    stdin: Vec<u8>,
) -> (ExitCode, Vec<u8>, Vec<u8>) {
    set_build(BUILD, LONG_VERSION);
    shed_commands::call(serve::SERVE, args, stdin)
}

/// The [`Guest`] that is `shed --dir DIR serve --sample SECS`, in this thread's host.
pub fn guest(host: Arc<Host>, dir: &Path, sample: f64) -> Result<Guest, shed_host::Error> {
    set_build(BUILD, LONG_VERSION);
    let every = Duration::from_secs_f64(sample);
    let again = serve::restart(host.exe().to_owned(), Some(dir), sample);
    Guest::start(host, Paths::in_dir(dir), every, again, serve::HOOKS)
}
