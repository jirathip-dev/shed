mod agents;
pub mod cloud;
mod ctl;
mod held;
mod shell;
mod stats;

use std::ffi::OsStr;
use std::fs::File;
use std::io::Write as _;
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use shed_host::host::{self, Host};
use shed_host::runner::{Run, Takes, stand_in_for};

use shell::{known, one};

type Program = (&'static str, Takes, fn(&Run) -> i32);

const PROGRAMS: [Program; 14] = [
    ("sysctl", |a| first(a, "-n"), stats::sysctl),
    ("vm_stat", <[String]>::is_empty, stats::vm_stat),
    ("df", |a| first(a, "-Pk"), stats::df),
    (cloud::PROVIDER, |_| true, cloud::provider),
    ("python3", agents::known, agents::python3),
    ("launchctl", |_| true, |r| refuses("launchctl", r)),
    ("systemctl", |_| true, |r| refuses("systemctl", r)),
    ("sh", shell::reads, shell::sh),
    ("cat", |a| known("cat", a), |r| one("cat", r)),
    ("echo", |a| known("echo", a), |r| one("echo", r)),
    ("seq", |a| known("seq", a), |r| one("seq", r)),
    ("sleep", |a| known("sleep", a), |r| one("sleep", r)),
    ("false", |_| true, |_| 1),
    ("true", |_| true, |_| 0),
];

fn first(args: &[String], is: &str) -> bool {
    args.first().is_some_and(|a| a == is)
}

/// Runs `f` on a host that has them, with this process's variables.
pub fn within<T>(f: impl FnOnce() -> T) -> T {
    let at = ("/shed".into(), "/".into());
    let host = Host::new(std::env::vars_os().collect(), at, None);
    host::within(Some(Arc::clone(&host)), || {
        stand_in_all(&host);
        f()
    })
}

/// Makes `host` run them, but for those its test has a fake of its own for.
pub fn stand_in_all(host: &Host) {
    let path = host.vars().get(OsStr::new("PATH")).cloned();
    let dirs: Vec<PathBuf> = std::env::split_paths(&path.unwrap_or_default()).collect();
    let temp = std::env::temp_dir();
    let temps = [temp.canonicalize().unwrap_or_else(|_| temp.clone()), temp];
    let ctl = host.vars().contains_key(OsStr::new(crate::ctl::TOOLS));
    for (program, takes, stand) in PROGRAMS {
        let found = dirs.iter().find(|d| d.join(program).exists());
        let own = found.is_some_and(|d| temps.iter().any(|t| d.starts_with(t)));
        if !(own || ctl && ["launchctl", "systemctl"].contains(&program)) {
            stand_in_for(program, takes, Arc::new(move |run| stand(&run)));
        }
    }
    ctl::stand_in(host);
}

fn var(name: &str) -> Option<String> {
    let host = host::given().expect("a stand-in has a host");
    let set = host.vars().get(OsStr::new(name))?;
    Some(set.to_string_lossy().into_owned())
}

fn appended(file: &Path, line: &str) {
    let log = File::options().append(true).create(true).open(file);
    let mut log = log.expect("a log");
    log.write_all(format!("{line}\n").as_bytes())
        .expect("logged");
}

fn refuses(name: &str, run: &Run) -> i32 {
    let why = "a test reached the host's service manager";
    complains(run, &format!("{name} {}: {why}", run.args.join(" ")))
}

fn complains(run: &Run, why: &str) -> i32 {
    if let Some(mut stderr) = run.stderr.as_ref() {
        writeln!(stderr, "{why}").ok();
    }
    1
}

fn says(mut line: &UnixStream, text: &str) -> i32 {
    i32::from(line.write_all(text.as_bytes()).is_err())
}
