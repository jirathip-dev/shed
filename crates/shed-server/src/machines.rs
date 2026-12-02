use std::fmt::Write as _;
use std::fs;
use std::io::{self, BufRead as _};
use std::os::fd::OwnedFd;
use std::os::unix::fs::DirBuilderExt as _;
use std::os::unix::net::UnixStream;
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde::Serialize;
use serde_json::Value;

use crate::Error;
use crate::proto::{
    BUILD, ErrorCode, ExecParams, ExecResult, MachineStats, Method, RpcError, StatsParams,
};
use shed_client::Conn;
use shed_core::runner::Child;

const CONNECT_TIMEOUT: u32 = 10;
const HELLO_TIMEOUT: Duration = Duration::from_secs(20);

const SAID_WAIT: Duration = Duration::from_secs(1);
static WRITES: AtomicU64 = AtomicU64::new(0);

/// A machine: a name and the `ssh` target it stands for.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Machine {
    /// The name `--on` takes.
    pub name: String,
    /// The `ssh` target, `[user@]host`.
    pub target: String,
}

fn bad_name(name: &str) -> bool {
    name.is_empty()
        || !name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

fn bad_target(target: &str) -> bool {
    target.is_empty()
        || target.starts_with('-')
        || target
            .chars()
            .any(|c| c.is_whitespace() || c.is_control() || c == '"' || c == '\\')
}

pub fn load(path: &Path) -> Result<Vec<Machine>, Error> {
    let text = match fs::read_to_string(path) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        text => text?,
    };
    let mut machines = Vec::new();
    let mut table = None;
    for (n, line) in text.lines().enumerate() {
        let line = line.trim();
        let fail = |what: &str| Error::Config(format!("{}:{}: {what}", path.display(), n + 1));
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if let Some(name) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
            if !["machines", "script", "sessions"].contains(&name.trim()) {
                return Err(fail(&format!(
                    "unknown table [{name}]; shed knows [machines], [script] and [sessions]"
                )));
            }
            table = Some(name.trim() == "machines");
            continue;
        }
        if table == Some(false) {
            continue;
        }
        let Some((name, value)) = line.split_once('=') else {
            return Err(fail("expected name = \"ssh-target\""));
        };
        let (name, value) = (name.trim(), value.trim());
        if table.is_none() {
            return Err(fail(&format!(
                "unknown key {name}; put machines under [machines]"
            )));
        }
        let target = value.strip_prefix('"').and_then(|v| v.strip_suffix('"'));
        match target {
            Some(target) if !bad_name(name) && !bad_target(target) => machines.push(Machine {
                name: name.to_owned(),
                target: target.to_owned(),
            }),
            _ => return Err(fail("expected name = \"ssh-target\"")),
        }
    }
    Ok(machines)
}

pub fn save(path: &Path, machines: &[Machine]) -> Result<(), Error> {
    let mut text = String::from("# shed machines; edit with `shed machine add|rm`.\n[machines]\n");
    for m in machines {
        writeln!(text, "{} = \"{}\"", m.name, m.target).ok();
    }
    let old = fs::read_to_string(path).unwrap_or_default();
    let mut kept = false;
    for line in old.lines() {
        if let Some(name) = line
            .trim()
            .strip_prefix('[')
            .and_then(|l| l.strip_suffix(']'))
        {
            kept = ["script", "sessions"].contains(&name.trim());
        }
        if kept {
            writeln!(text, "{line}").ok();
        }
    }
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
    let n = WRITES.fetch_add(1, Ordering::Relaxed);
    let tmp = path.with_extension(format!("toml.{}.{n}.tmp", shed_core::runner::pid()));
    fs::write(&tmp, text)?;
    fs::rename(&tmp, path)?;
    Ok(())
}

pub fn add(path: &Path, name: &str, target: &str) -> Result<Machine, Error> {
    if bad_name(name) {
        return Err(Error::Config(format!(
            "machine name {name:?}: use letters, digits, - and _"
        )));
    }
    if bad_target(target) {
        return Err(Error::Config(format!(
            "ssh target {target:?}: use [user@]host, no spaces or quotes"
        )));
    }
    let mut machines = load(path)?;
    let machine = Machine {
        name: name.to_owned(),
        target: target.to_owned(),
    };
    match machines.iter().find(|m| m.name == name) {
        Some(m) if *m == machine => return Ok(machine),
        Some(_) => {
            return Err(Error::Config(format!(
                "machine {name} exists; `shed machine rm {name}` first"
            )));
        }
        None => {}
    }
    machines.push(machine.clone());
    save(path, &machines)?;
    Ok(machine)
}

pub fn remove(path: &Path, name: &str) -> Result<Machine, Error> {
    let mut machines = load(path)?;
    let at = machines
        .iter()
        .position(|m| m.name == name)
        .ok_or_else(|| Error::NoMachine(name.to_owned()))?;
    let machine = machines.remove(at);
    save(path, &machines)?;
    Ok(machine)
}

pub fn find(path: &Path, name: &str) -> Result<Machine, Error> {
    load(path)?
        .into_iter()
        .find(|m| m.name == name)
        .ok_or_else(|| Error::NoMachine(name.to_owned()))
}

pub fn connect(machine: &Machine, control_dir: &Path, autostart: bool) -> Result<Conn, Error> {
    let (conn, ssh, _) = dial(machine, control_dir, autostart, false)?;
    ssh.keep();
    Ok(conn)
}

pub(crate) fn line(
    machine: &Machine,
    control_dir: &Path,
) -> Result<(Conn, UnixStream, Said), Error> {
    let (conn, ssh, line) = dial(machine, control_dir, false, true)?;
    Ok((conn, line, ssh.keep()))
}

#[derive(Clone, Default)]
pub(crate) struct Said(Arc<Mutex<Option<String>>>);

impl Said {
    fn listen(stderr: io::PipeReader) -> (Self, mpsc::Receiver<()>) {
        let (said, (done, ended)) = (Self::default(), mpsc::channel());
        let last = said.clone();
        std::thread::spawn(move || {
            for line in io::BufReader::new(stderr).lines().map_while(Result::ok) {
                let line = line.trim();
                if !line.is_empty() {
                    *crate::lock(&last.0) = Some(line.to_owned());
                }
            }
            done.send(()).ok();
        });
        (said, ended)
    }

    pub(crate) fn last(&self) -> Option<String> {
        crate::lock(&self.0).clone()
    }
}

struct Ssh(Option<Child>, Said);

impl Ssh {
    fn keep(mut self) -> Said {
        if let Some(mut child) = self.0.take() {
            std::thread::spawn(move || child.wait());
        }
        self.1.clone()
    }
}

impl Drop for Ssh {
    fn drop(&mut self) {
        if let Some(mut child) = self.0.take() {
            child.kill().ok();
            std::thread::spawn(move || child.wait());
        }
    }
}

pub(crate) struct Ends(Arc<Mutex<(bool, Option<Ssh>)>>);

impl Drop for Ends {
    fn drop(&mut self) {
        let mut slot = crate::lock(&self.0);
        slot.0 = true;
        slot.1.take();
    }
}

pub(crate) fn alone(
    machine: &Machine,
    control_dir: &Path,
) -> (
    impl FnOnce(Method, &Value) -> Result<Value, Error> + Send + 'static,
    Ends,
) {
    let (machine, control_dir) = (machine.clone(), control_dir.to_owned());
    let ending = Arc::new(Mutex::new((false, None)));
    let ends = Ends(Arc::clone(&ending));
    let call = move |method, params: &Value| {
        let (mut conn, ssh, _) = dial(&machine, &control_dir, false, true)?;
        let mut slot = crate::lock(&ending);
        if slot.0 {
            return Err(io::Error::from(io::ErrorKind::Interrupted).into());
        }
        slot.1 = Some(ssh);
        drop(slot);
        Ok(conn.call(method, params)?)
    };
    (call, ends)
}

fn dial(
    machine: &Machine,
    control_dir: &Path,
    autostart: bool,
    as_link: bool,
) -> Result<(Conn, Ssh, UnixStream), Error> {
    let (ours, theirs) = UnixStream::pair()?;
    let line = ours.try_clone()?;
    line.set_read_timeout(Some(HELLO_TIMEOUT))?;
    fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(control_dir)
        .ok();
    let mut args = vec![];
    for option in [
        "BatchMode=yes".to_owned(),
        format!("ConnectTimeout={CONNECT_TIMEOUT}"),
        "ControlMaster=auto".to_owned(),
        format!("ControlPath={}", control_dir.join("ssh-%C").display()),
        "ControlPersist=60".to_owned(),
    ] {
        args.extend(["-o".to_owned(), option]);
    }
    args.extend(["--", &machine.target].map(str::to_owned));
    args.push(remote_connect(autostart));
    let (stderr, said) = io::pipe()?;
    let child = shed_core::runner::over("ssh", args, OwnedFd::from(theirs), Some(said.into()))?;
    let (said, ended) = Said::listen(stderr);
    let ssh = Ssh(Some(child), said.clone());
    let conn = if as_link {
        Conn::over_link(ours)
    } else {
        Conn::over(ours)
    };
    match conn {
        Err(shed_client::Error::Version {
            theirs, refusal, ..
        }) => {
            let there = match (theirs, refusal) {
                (Some(theirs), _) => theirs.label(),
                (None, e) => {
                    let message = e.map(|e| e.message).unwrap_or_default();
                    let there = message.split(" / server ").nth(1).unwrap_or_default();
                    let there = there.split(" protocol ").next().unwrap_or_default();
                    there.to_owned()
                }
            };
            Err(Error::MachineVersion {
                machine: machine.name.clone(),
                here: BUILD.to_owned(),
                there,
            })
        }
        Err(shed_client::Error::Bad(_) | shed_client::Error::Io { .. }) => {
            drop(ssh);
            ended.recv_timeout(SAID_WAIT).ok();
            Err(Error::Unreachable {
                machine: machine.name.clone(),
                target: machine.target.clone(),
                said: said.last().unwrap_or_else(|| "ssh said nothing".to_owned()),
            })
        }
        conn => {
            let conn = conn?;
            line.set_read_timeout(None)?;
            Ok((conn, ssh, line))
        }
    }
}

fn remote_connect(autostart: bool) -> String {
    let flag = if autostart { " --autostart" } else { "" };
    format!(
        "s=$(command -v shed) || s=\"$HOME/.local/bin/shed\"; [ -x \"$s\" ] || \
         {{ echo 'shed: not on the non-login ssh PATH nor at ~/.local/bin/shed' >&2; exit 127; }}; \
         exec \"$s\" connect{flag}"
    )
}

pub(crate) fn facts(calls: &mut Conn) -> [Option<String>; 3] {
    let script = "uname -s; uname -m; printf '%s\\n' \"$HOME\"";
    let params = ExecParams {
        cmd: ["sh", "-c", script].map(str::to_owned).into(),
        timeout: Some(10.0),
        ..ExecParams::default()
    };
    let ran = calls.call::<_, ExecResult>(Method::Exec, &params);
    let out = ran.map(|r| String::from_utf8_lossy(&r.stdout).into_owned());
    let out = out.unwrap_or_default();
    let mut lines = out.lines().map(str::to_owned);
    let mut next = || lines.next().filter(|l| !l.is_empty());
    [next().map(|os| os.to_lowercase()), next(), next()]
}

pub(crate) fn refusal(e: Error) -> RpcError {
    match e {
        Error::Io(e) => RpcError::new(ErrorCode::Io, e),
        e => RpcError::new(ErrorCode::InvalidParams, e),
    }
}

const CALL_BOUND: Duration = Duration::from_secs(10);

pub(crate) fn bound(method: Method, params: &Value) -> Option<Duration> {
    let timeout = params.get("timeout").and_then(Value::as_f64);
    let timeout = timeout.and_then(|t| Duration::try_from_secs_f64(t).ok());
    match method {
        Method::Wait
        | Method::Script
        | Method::Run
        | Method::Send
        | Method::FileRead
        | Method::FileWrite => None,
        Method::Exec => timeout.map(|t| t + CALL_BOUND),
        _ => Some(CALL_BOUND),
    }
}

/// How long a machine has to answer `machine.stats` before it counts as offline.
pub const STATS_TIMEOUT: Duration = Duration::from_secs(5);

/// A machine that did not answer `machine.stats` within [`STATS_TIMEOUT`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Offline {
    /// The machine.
    pub machine: String,
    /// Always `false`.
    pub online: bool,
    /// When it last answered (unix seconds); `None` if never.
    pub last_seen: Option<u64>,
}

pub fn stats(
    machine: &Machine,
    control_dir: &Path,
    seen_dir: &Path,
    params: StatsParams,
) -> Result<Result<MachineStats, Offline>, Error> {
    let (tx, rx) = mpsc::channel();
    let (m, dir) = (machine.clone(), control_dir.to_owned());
    std::thread::spawn(move || {
        tx.send(
            connect(&m, &dir, false).and_then(|mut c| Ok(c.call(Method::MachineStats, &params)?)),
        )
        .ok();
    });
    let seen = seen_dir.join(&machine.name);
    match rx.recv_timeout(STATS_TIMEOUT) {
        Ok(Ok(stats)) => {
            fs::create_dir_all(seen_dir).ok();
            fs::write(&seen, shed_core::clock::unix_now().to_string()).ok();
            Ok(Ok(stats))
        }
        Ok(Err(e @ Error::MachineVersion { .. })) => Err(e),
        _ => Ok(Err(Offline {
            machine: machine.name.clone(),
            online: false,
            last_seen: fs::read_to_string(&seen)
                .ok()
                .and_then(|t| t.trim().parse().ok()),
        })),
    }
}

#[must_use]
pub fn backoff(failures: u32) -> Duration {
    let secs = if failures < 5 {
        5
    } else {
        5 << (failures - 4).min(4)
    };
    Duration::from_secs(secs.min(60))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dir(name: &str) -> std::path::PathBuf {
        crate::temp_dir(&format!("machines-{name}"))
    }

    #[test]
    fn the_script_and_sessions_tables_are_skipped_and_kept() {
        let path = dir("script").join("config.toml");
        let script = "[script]\nguard = [\n  \"drover\", \"guard\",\n]\nguard_timeout = 5\n\
                      [sessions]\nkeep_days = 7\n";
        fs::write(
            &path,
            format!("[machines]\nbox = \"box.example\"\n{script}"),
        )
        .unwrap();
        add(&path, "b2", "b2.example").unwrap();
        let names: Vec<String> = load(&path).unwrap().into_iter().map(|m| m.name).collect();
        assert_eq!(names, ["box", "b2"]);
        assert!(fs::read_to_string(&path).unwrap().ends_with(script));
    }

    #[test]
    fn add_ls_rm_round_trip_through_the_file() {
        let path = dir("round").join("config.toml");
        assert_eq!(load(&path).unwrap(), vec![]);
        add(&path, "box", "user@box.example").unwrap();
        add(&path, "b2", "b2.example").unwrap();
        let text = fs::read_to_string(&path).unwrap();
        assert!(text.contains("[machines]\nbox = \"user@box.example\"\nb2 = \"b2.example\"\n"));
        assert_eq!(find(&path, "b2").unwrap().target, "b2.example");
        assert!(matches!(add(&path, "box", "x"), Err(Error::Config(_))));
        add(&path, "box", "user@box.example").unwrap();
        assert_eq!(
            fs::read_to_string(&path).unwrap(),
            text,
            "the same pair twice is one"
        );
        assert_eq!(remove(&path, "box").unwrap().target, "user@box.example");
        assert!(matches!(remove(&path, "box"), Err(Error::NoMachine(_))));
        assert_eq!(load(&path).unwrap().len(), 1);
    }

    #[test]
    fn parallel_writes_never_share_a_temp_file() {
        let path = dir("parallel").join("config.toml");
        std::thread::scope(|s| {
            for t in 0..8 {
                let path = &path;
                s.spawn(move || {
                    for n in 0..50 {
                        let m = Machine {
                            name: format!("m{t}"),
                            target: format!("h{n}.example"),
                        };
                        save(path, &[m]).unwrap();
                    }
                });
            }
        });
        assert_eq!(load(&path).unwrap().len(), 1);
        let left: Vec<_> = fs::read_dir(path.parent().unwrap()).unwrap().collect();
        assert_eq!(left.len(), 1, "{left:?}");
    }

    #[test]
    fn the_berth_release_config_loads() {
        let path = dir("berth").join("config.toml");
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        let old = "# berth machines; edit with `berth machine add|rm`.\n[machines]\nbox = \"user@box.example\"\n";
        fs::write(&path, old).unwrap();
        assert_eq!(find(&path, "box").unwrap().target, "user@box.example");
    }

    #[test]
    fn the_remote_command_falls_back_to_local_bin() {
        let plain = remote_connect(false);
        assert!(plain.starts_with("s=$(command -v shed) || s=\"$HOME/.local/bin/shed\";"));
        assert!(plain.ends_with("exec \"$s\" connect"), "{plain}");
        assert!(remote_connect(true).ends_with("exec \"$s\" connect --autostart"));
    }

    #[test]
    fn reconnects_follow_the_backoff_schedule() {
        let secs = |n| backoff(n).as_secs();
        assert_eq!(
            (0..10).map(secs).collect::<Vec<_>>(),
            [5, 5, 5, 5, 5, 10, 20, 40, 60, 60]
        );
    }

    #[test]
    fn bad_names_targets_and_files_are_refused() {
        let path = dir("bad").join("config.toml");
        for (name, target) in [
            ("", "h"),
            ("a b", "h"),
            ("a", ""),
            ("a", "-oProxyCommand=x"),
            ("a", "h\""),
            ("a", "h x"),
        ] {
            assert!(matches!(add(&path, name, target), Err(Error::Config(_))));
        }
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        for (text, hint) in [
            ("[other]\n", "unknown table [other]"),
            ("box = \"h\"\n", "unknown key box"),
            ("[machines]\nbox = h\n", ":2: expected"),
            ("[machines]\nbox\n", ":2: expected"),
        ] {
            fs::write(&path, text).unwrap();
            let e = load(&path).unwrap_err().to_string();
            assert!(e.contains(hint), "{e}");
        }
    }
}
