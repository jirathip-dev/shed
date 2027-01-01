use std::cell::RefCell;
use std::collections::BTreeSet;
use std::ffi::OsString;
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::Mutex;

use shed_client::Conn;
use shed_host::proto::{LsParams, Method, TerminalInfo};
use shed_host::{Paths, clock, runner::one_at_a_time};

struct Made(RefCell<Vec<PathBuf>>);

impl Drop for Made {
    fn drop(&mut self) {
        for dir in self.0.borrow().iter() {
            clock::poll(clock::PATIENCE, || {
                std::fs::remove_dir_all(dir).ok();
                !dir.exists()
            });
        }
    }
}

thread_local!(static MADE: Made = const { Made(RefCell::new(Vec::new())) });

pub fn temp_dir(name: &str) -> PathBuf {
    static NAMES: Mutex<BTreeSet<String>> = Mutex::new(BTreeSet::new());
    let dir = std::env::temp_dir().join(format!("shed-{name}-{}", std::process::id()));
    let ours = MADE.with(|m| m.0.borrow().contains(&dir));
    let new = NAMES.lock().expect("names").insert(name.to_owned());
    assert!(ours || new, "two tests share the temp dir {name}");
    std::fs::remove_dir_all(&dir).ok();
    std::fs::create_dir_all(&dir).expect("temp dir");
    MADE.with(|m| m.0.borrow_mut().push(dir.clone()));
    dir.canonicalize().expect("canonical temp dir")
}

/// `PATH` with `dirs` first, then one whose `launchctl`, `systemctl` and agents refuse: no test may reach this host's.
pub fn path_from(dirs: &[&Path]) -> OsString {
    let path = std::env::var_os("PATH").unwrap_or_default();
    let refusing = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/no-ctl");
    let first = dirs.iter().map(|d| (*d).to_owned());
    let all = first.chain([refusing]).chain(std::env::split_paths(&path));
    std::env::join_paths(all).expect("a folder PATH can name")
}

pub fn eventually(what: &str, check: impl FnMut() -> bool) {
    assert!(
        clock::poll(clock::PATIENCE, check),
        "timed out waiting for {what}"
    );
}

pub struct Server(pub Child, pub PathBuf);

impl Server {
    pub fn start(dir: &Path) -> Self {
        Self::sampling(dir, "3600")
    }

    pub fn sampling(dir: &Path, secs: &str) -> Self {
        Self::with_env(dir, secs, &[])
    }

    pub fn with_env(dir: &Path, secs: &str, env: &[(&str, &str)]) -> Self {
        Self::of(Path::new(env!("CARGO_BIN_EXE_shed")), dir, secs, env)
    }

    pub fn of(exe: &Path, dir: &Path, secs: &str, env: &[(&str, &str)]) -> Self {
        let mut serve = Command::new(exe);
        serve
            .args(["serve", "--sample", secs, "--dir"])
            .arg(dir)
            .env("PATH", path_from(&[]))
            .env("HOME", dir)
            .env("SHELL", "/bin/sh")
            .env("PS1", "$ ")
            .env_remove("ENV")
            .env_remove("SHED_ACP_HIBERNATE_AFTER")
            .envs(env.iter().copied())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        let child = one_at_a_time(|| serve.spawn()).expect("shed serve starts");
        let socket = Paths::in_dir(dir).socket;
        let server = Self(child, socket.clone());
        eventually("the socket", || UnixStream::connect(&socket).is_ok());
        server
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        let lanes: Vec<TerminalInfo> = Conn::connect(&self.1)
            .and_then(|mut c| c.call(Method::Ls, &LsParams::default()))
            .unwrap_or_default();
        for pid in lanes
            .iter()
            .filter(|t| t.acp.is_some())
            .filter_map(|t| t.pid)
        {
            let group = format!("-{pid}");
            let mut kill = Command::new("kill");
            kill.args(["-KILL", "--", &group]);
            one_at_a_time(|| kill.status()).ok();
        }
        self.0.kill().ok();
        self.0.wait().ok();
    }
}
