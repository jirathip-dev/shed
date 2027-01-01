#[path = "../common/mod.rs"]
mod spawned;

use std::collections::BTreeMap;
use std::ffi::{OsStr, OsString};
use std::io;
use std::os::unix::process::ExitStatusExt as _;
use std::path::{Path, PathBuf};
use std::process::{ExitCode, ExitStatus, Output};
use std::sync::Arc;
use std::sync::mpsc::{Receiver, channel};
use std::time::Duration;

use sha2::Digest as _;
use shed_host::clock::Hands;
use shed_host::host::{self, Host};
use shed_host::runner::{Stand, stand_in};
use shed_server::guest::Guest;

use crate::spawn::Program;

pub use spawned::{Server as Process, eventually, path_from, temp_dir};

type Vars = BTreeMap<OsString, OsString>;

fn vars() -> Vars {
    let ours = |name: &OsStr| name.to_str().is_some_and(|n| n.starts_with("SHED"));
    let mut vars: Vars = std::env::vars_os().filter(|(k, _)| !ours(k)).collect();
    vars.insert("PATH".into(), path_from(&[]));
    vars
}

fn exe_and_cwd(exe: &Path) -> (PathBuf, PathBuf) {
    (exe.to_owned(), env!("CARGO_MANIFEST_DIR").into())
}

/// What the servers and commands of one test share: a clock it moves by hand and the programs it stands in for.
#[derive(Clone, Default)]
pub struct Lab {
    pub hands: Hands,
    pub programs: Vec<(&'static str, Stand)>,
}

fn host(vars: Vars, at: (PathBuf, PathBuf), lab: Option<&Lab>) -> Arc<Host> {
    let host = Host::new(vars, at, lab.map(|l| l.hands.clone()));
    host::within(Some(Arc::clone(&host)), || {
        crate::stand::stand_in_all(&host);
        let bridge = format!("{} acp-bridge", host.exe().display());
        stand_in(&bridge, Arc::new(shed_lane::stand));
        stand_in(crate::agent::FAKE, Arc::new(crate::agent::stand));
        for (program, stand) in lab.iter().flat_map(|l| &l.programs) {
            stand_in(program, Arc::clone(stand));
        }
    });
    host
}

/// `shed serve` on threads of this process, with the agents it started, and the clock they share.
pub struct Server(Option<Guest>, pub Hands);

impl Server {
    pub fn start(dir: &Path) -> Self {
        Self::sampling(dir, "3600")
    }

    pub fn sampling(dir: &Path, secs: &str) -> Self {
        Self::with_env(dir, secs, &[])
    }

    pub fn with_env(dir: &Path, secs: &str, env: &[(&str, &str)]) -> Self {
        Self::of(Path::new(crate::SHED), dir, secs, env, None)
    }

    pub fn of(exe: &Path, dir: &Path, secs: &str, env: &[(&str, &str)], lab: Option<&Lab>) -> Self {
        let mut vars = vars();
        vars.remove(OsStr::new("ENV"));
        let home = dir.to_str().expect("utf-8");
        let set = [("HOME", home), ("SHELL", "/bin/sh"), ("PS1", "$ ")];
        vars.extend(set.iter().chain(env).map(|(k, v)| (k.into(), v.into())));
        let own = Lab::default();
        let lab = lab.unwrap_or(&own);
        let host = host(vars, exe_and_cwd(exe), Some(lab));
        let secs = secs.parse().expect("seconds");
        let guest = shed_cli::guest(host, dir, secs).expect("shed serve starts");
        Self(Some(guest), lab.hands.clone())
    }

    /// Ends it as SIGTERM does.
    pub fn stop(&mut self) {
        let guest = self.0.take().expect("it runs");
        guest.stop().expect("shed serve stops");
    }
}

/// The `shed` command on this thread, with `std::process::Command`'s shape.
#[derive(Clone)]
pub struct Shed {
    exe: PathBuf,
    args: Vec<OsString>,
    vars: Vars,
    cwd: Option<PathBuf>,
    stdin: Vec<u8>,
    lab: Option<Lab>,
}

impl Shed {
    pub fn new(exe: impl AsRef<Path>) -> Self {
        Self {
            exe: exe.as_ref().to_owned(),
            args: Vec::new(),
            vars: vars(),
            cwd: None,
            stdin: Vec::new(),
            lab: None,
        }
    }

    pub fn arg(&mut self, arg: impl AsRef<OsStr>) -> &mut Self {
        self.args([arg])
    }

    pub fn args<A: AsRef<OsStr>>(&mut self, args: impl IntoIterator<Item = A>) -> &mut Self {
        let args = args.into_iter().map(|a| a.as_ref().to_owned());
        self.args.extend(args);
        self
    }

    pub fn env(&mut self, key: impl AsRef<OsStr>, value: impl AsRef<OsStr>) -> &mut Self {
        self.envs([(key, value)])
    }

    pub fn envs<K: AsRef<OsStr>, V: AsRef<OsStr>>(
        &mut self,
        vars: impl IntoIterator<Item = (K, V)>,
    ) -> &mut Self {
        let vars = vars.into_iter();
        let vars = vars.map(|(k, v)| (k.as_ref().to_owned(), v.as_ref().to_owned()));
        self.vars.extend(vars);
        self
    }

    pub fn env_remove(&mut self, key: impl AsRef<OsStr>) -> &mut Self {
        self.vars.remove(key.as_ref());
        self
    }

    pub fn current_dir(&mut self, dir: impl AsRef<Path>) -> &mut Self {
        self.cwd = Some(dir.as_ref().to_owned());
        self
    }

    pub fn typed(&mut self, stdin: impl Into<Vec<u8>>) -> &mut Self {
        self.stdin = stdin.into();
        self
    }

    pub fn lab(&mut self, lab: &Lab) -> &mut Self {
        self.lab = Some(lab.clone());
        self
    }

    fn serves(&self) -> bool {
        let serves = |a: &OsString| a == "--autostart" || a == "serve";
        self.args.iter().any(serves)
    }

    /// Its output, run as a process of its own.
    pub fn forked(&self) -> io::Result<Output> {
        let mut command = Program::new(&self.exe);
        if let Some(cwd) = &self.cwd {
            command.current_dir(cwd);
        }
        assert!(self.stdin.is_empty(), "a server reads no stdin");
        command.args(&self.args).env_clear().envs(&self.vars);
        command.output()
    }

    pub fn output(&mut self) -> io::Result<Output> {
        if self.serves() {
            return self.forked();
        }
        let (exe, cwd) = exe_and_cwd(&self.exe);
        let at = (exe, self.cwd.clone().unwrap_or(cwd));
        let host = host(self.vars.clone(), at, self.lab.as_ref());
        let (args, stdin) = (self.args.clone(), self.stdin.clone());
        let ran = host::within(Some(host), || shed_cli::call(args, stdin));
        let (code, stdout, stderr) = ran;
        let code = (0..=u8::MAX).find(|n| ExitCode::from(*n) == code);
        Ok(Output {
            status: ExitStatus::from_raw(i32::from(code.expect("an exit code")) << 8),
            stdout,
            stderr,
        })
    }

    /// Its output, once it ends.
    pub fn started(&self) -> Receiver<Output> {
        let (tx, rx) = channel();
        let mut shed = self.clone();
        std::thread::spawn(move || shed.output().map(|out| tx.send(out)));
        rx
    }

    /// Its output, unless it takes longer than `bound`: then it is left behind.
    pub fn within(&self, bound: Duration) -> Option<Output> {
        self.started().recv_timeout(bound).ok()
    }

    pub fn status(&mut self) -> io::Result<ExitStatus> {
        self.output().map(|out| out.status)
    }
}

pub fn shed(dir: &Path, args: &[&str]) -> Output {
    let out = Shed::new(crate::SHED)
        .arg("--dir")
        .arg(dir)
        .args(args)
        .output();
    out.expect("shed runs")
}

pub fn ok(dir: &Path, args: &[&str]) -> String {
    let out = shed(dir, args);
    assert!(out.status.success(), "shed {args:?} failed: {out:?}");
    String::from_utf8_lossy(&out.stdout).into_owned()
}

pub fn sha256(data: &[u8]) -> String {
    use std::fmt::Write as _;
    let mut hex = String::new();
    for byte in sha2::Sha256::digest(data) {
        write!(hex, "{byte:02x}").expect("a string takes it");
    }
    hex
}

pub(crate) fn start_and_two_turns(phases: &[serde_json::Value]) {
    let names: Vec<&str> = phases.iter().filter_map(|e| e["phase"].as_str()).collect();
    let turn = ["prompted", "first_token"];
    let want = [&["spawned", "ready"][..], &turn, &turn].concat();
    assert_eq!(names, want, "{phases:?}");
    let at: Vec<u64> = phases.iter().filter_map(|e| e["at_ms"].as_u64()).collect();
    assert_eq!(at.len(), phases.len());
    assert!(at.is_sorted(), "{at:?}");
}
