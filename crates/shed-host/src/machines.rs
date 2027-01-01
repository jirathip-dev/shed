use std::fmt::Write as _;
use std::fs;
use std::io::{self, BufRead as _};
use std::net::Shutdown;
use std::os::fd::OwnedFd;
use std::os::unix::fs::{DirBuilderExt as _, MetadataExt as _};
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::Error;
use crate::proto::{ErrorCode, ExecParams, ExecResult, Method, RpcError, build};
use shed_client::Conn;
use shed_core::clock;
use shed_core::runner::Over;

const CONNECT_TIMEOUT: u32 = 10;
const HELLO_TIMEOUT: Duration = Duration::from_secs(15);

const SAID_WAIT: Duration = Duration::from_secs(1);
static WRITES: AtomicU64 = AtomicU64::new(0);

/// A machine: a name and the `ssh` target it stands for.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Machine {
    /// The name `--on` takes.
    pub name: String,
    /// The `ssh` target, `[user@]host`.
    pub target: String,
    /// The `ssh` config file it is reached with (`ssh -F`), in place of the user's own.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ssh_config: Option<PathBuf>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Row {
    target: String,
    ssh_config: PathBuf,
}

impl Machine {
    /// The `ssh` arguments that pick its config file: none, or `-F` and a file only this user can change.
    pub fn picks(&self) -> Result<Vec<String>, Error> {
        let Some(path) = &self.ssh_config else {
            return Ok(Vec::new());
        };
        let bad = |why: &str| Error::Config(format!("ssh config {}: {why}", path.display()));
        let meta = fs::metadata(path).map_err(|e| bad(&e.to_string()))?;
        if !meta.is_file() {
            return Err(bad("not a file"));
        }
        if meta.uid() != rustix::process::geteuid().as_raw() || meta.mode() & 0o022 != 0 {
            return Err(bad("must be yours, and no one else may write to it"));
        }
        Ok(vec!["-F".to_owned(), path.display().to_string()])
    }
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

fn bad_config(path: &Path) -> bool {
    let plain = |p: &str| !p.contains(|c: char| c.is_control() || c == '"' || c == '\\');
    !path.is_absolute() || !path.to_str().is_some_and(plain)
}

fn row(name: &str, value: &str) -> Option<Machine> {
    let (target, ssh_config) = if value.starts_with('{') {
        let table: toml::Table = toml::from_str(&format!("row = {value}")).ok()?;
        let row: Row = table.get("row")?.clone().try_into().ok()?;
        (row.target, Some(row.ssh_config))
    } else {
        let target = value.strip_prefix('"')?.strip_suffix('"')?;
        (target.to_owned(), None)
    };
    check(name, &target, ssh_config).ok()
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
            let trimmed = name.trim();
            if ![
                "machines", "script", "sessions", "usage", "models", "update",
            ]
            .contains(&trimmed)
            {
                return Err(fail(&format!(
                    "unknown table [{name}]; shed knows [machines], [script], [sessions], [usage], [models] and [update]"
                )));
            }
            table = Some(trimmed == "machines");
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
        let machine = row(name, value).ok_or_else(|| {
            fail("expected name = \"ssh-target\", or name = { target = \"..\", ssh_config = \"/..\" }")
        })?;
        machines.push(machine);
    }
    Ok(machines)
}

pub fn save(path: &Path, machines: &[Machine]) -> Result<(), Error> {
    let mut text = String::from("# shed machines; edit with `shed machine add|rm`.\n[machines]\n");
    for m in machines {
        let (name, target) = (&m.name, &m.target);
        match &m.ssh_config {
            Some(c) => writeln!(
                text,
                "{name} = {{ target = \"{target}\", ssh_config = \"{}\" }}",
                c.display()
            ),
            None => writeln!(text, "{name} = \"{target}\""),
        }
        .ok();
    }
    let old = fs::read_to_string(path).unwrap_or_default();
    let mut kept = false;
    for line in old.lines() {
        if let Some(name) = line
            .trim()
            .strip_prefix('[')
            .and_then(|l| l.strip_suffix(']'))
        {
            kept = ["script", "sessions", "usage", "models", "update"].contains(&name.trim());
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

pub fn check(name: &str, target: &str, ssh_config: Option<PathBuf>) -> Result<Machine, Error> {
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
    if let Some(path) = ssh_config.as_deref().filter(|p| bad_config(p)) {
        return Err(Error::Config(format!(
            "ssh config {}: use an absolute path, no quotes",
            path.display()
        )));
    }
    Ok(Machine {
        name: name.to_owned(),
        target: target.to_owned(),
        ssh_config,
    })
}

pub fn put(path: &Path, machine: &Machine) -> Result<(), Error> {
    let mut machines = load(path)?;
    match machines.iter_mut().find(|m| m.name == machine.name) {
        Some(m) if m == machine => return Ok(()),
        Some(m) => m.clone_from(machine),
        None => machines.push(machine.clone()),
    }
    save(path, &machines)
}

pub fn take(path: &Path, name: &str) -> Result<(), Error> {
    let mut machines = load(path)?;
    let before = machines.len();
    machines.retain(|m| m.name != name);
    if machines.len() == before {
        return Ok(());
    }
    save(path, &machines)
}

pub fn find(path: &Path, name: &str) -> Result<Machine, Error> {
    load(path)?
        .into_iter()
        .find(|m| m.name == name)
        .ok_or_else(|| Error::NoMachine(name.to_owned()))
}

pub fn connect(machine: &Machine, control_dir: &Path, autostart: bool) -> Result<Conn, Error> {
    fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(control_dir)
        .ok();
    let (conn, ssh, _) = dial(machine, control_dir, autostart, false)?;
    ssh.keep();
    Ok(conn)
}

pub fn line(machine: &Machine, control_dir: &Path) -> Result<(Conn, UnixStream, Said), Error> {
    let (conn, ssh, line) = dial(machine, control_dir, false, true)?;
    Ok((conn, line, ssh.keep()))
}

#[derive(Clone, Default)]
pub struct Said(Arc<Mutex<Option<String>>>);

impl Said {
    fn listen(stderr: io::PipeReader) -> (Self, mpsc::Receiver<()>) {
        let (said, (done, ended)) = (Self::default(), mpsc::channel());
        let last = said.clone();
        shed_core::host::spawn(move || {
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

    #[must_use]
    pub fn last(&self) -> Option<String> {
        crate::lock(&self.0).clone()
    }
}

struct Ssh(Option<Over>, Said);

impl Ssh {
    fn keep(mut self) -> Said {
        if let Some(mut child) = self.0.take() {
            shed_core::host::spawn(move || child.wait());
        }
        self.1.clone()
    }
}

impl Drop for Ssh {
    fn drop(&mut self) {
        if let Some(mut child) = self.0.take() {
            child.kill();
            shed_core::host::spawn(move || child.wait());
        }
    }
}

pub struct Ends(Arc<Mutex<(bool, Option<Ssh>)>>);

impl Drop for Ends {
    fn drop(&mut self) {
        let mut slot = crate::lock(&self.0);
        slot.0 = true;
        slot.1.take();
    }
}

pub fn alone(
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
    let late = line.try_clone()?;
    let hello = clock::alarm(HELLO_TIMEOUT, move || drop(late.shutdown(Shutdown::Both)));
    let mut args = machine.picks()?;
    let shared = match machine.ssh_config {
        Some(_) => "none".to_owned(),
        None => control_dir.join("ssh-%C").display().to_string(),
    };
    for option in [
        "BatchMode=yes".to_owned(),
        format!("ConnectTimeout={CONNECT_TIMEOUT}"),
        "ControlMaster=auto".to_owned(),
        format!("ControlPath={shared}"),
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
                here: build().to_owned(),
                there,
            })
        }
        Err(shed_client::Error::Bad(_) | shed_client::Error::Io { .. }) => {
            drop(ssh);
            clock::recv(&ended, SAID_WAIT).ok();
            Err(Error::Unreachable {
                machine: machine.name.clone(),
                target: machine.target.clone(),
                said: said.last().unwrap_or_else(|| "ssh said nothing".to_owned()),
            })
        }
        conn => {
            let conn = conn?;
            drop(hello);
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

pub fn facts(calls: &mut Conn) -> [Option<String>; 3] {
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

#[must_use]
pub fn refusal(e: Error) -> RpcError {
    match e {
        Error::Io(e) => RpcError::new(ErrorCode::Io, e),
        e => RpcError::new(ErrorCode::InvalidParams, e),
    }
}

const CALL_BOUND: Duration = Duration::from_secs(10);

pub fn bound(method: Method, params: &Value) -> Option<Duration> {
    let timeout = params.get("timeout").and_then(Value::as_f64);
    let timeout = timeout.and_then(|t| Duration::try_from_secs_f64(t).ok());
    match method {
        Method::Wait | Method::Script | Method::Exec => timeout.map(|t| t + CALL_BOUND),
        Method::AccountLogin
        | Method::AccountAnswer
        | Method::AccountStatus
        | Method::AccountRm => None,
        _ => Some(CALL_BOUND),
    }
}

#[cfg(kani)]
mod laws {
    use super::{bad_name, bad_target};

    #[kani::proof]
    #[kani::unwind(5)]
    fn an_accepted_ssh_target_is_one_plain_word_and_no_option() {
        let bytes: [u8; 3] = kani::any();
        let len = kani::any_where(|n: &usize| *n <= bytes.len());
        let Ok(word) = std::str::from_utf8(&bytes[..len]) else {
            return;
        };
        let bytes = word.as_bytes();
        if !bad_target(word) {
            assert!(!bytes.is_empty() && bytes[0] != b'-');
            for b in bytes {
                assert!(*b > b' ' && *b != 0x7f && *b != b'"' && *b != b'\\');
            }
        }
        if !bad_name(word) {
            assert!(!bytes.is_empty());
            for b in bytes {
                assert!(b.is_ascii_alphanumeric() || *b == b'-' || *b == b'_');
            }
        }
    }
}

#[cfg(test)]
mod props;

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
        put(&path, &check("b2", "b2.example", None).unwrap()).unwrap();
        let names: Vec<String> = load(&path).unwrap().into_iter().map(|m| m.name).collect();
        assert_eq!(names, ["box", "b2"]);
        assert!(fs::read_to_string(&path).unwrap().ends_with(script));
    }

    #[test]
    fn put_ls_take_round_trip_through_the_file() {
        let path = dir("round").join("config.toml");
        assert_eq!(load(&path).unwrap(), vec![]);
        let m = |name, target| check(name, target, None).unwrap();
        put(&path, &m("box", "user@box.example")).unwrap();
        put(&path, &m("b2", "b2.example")).unwrap();
        let text = fs::read_to_string(&path).unwrap();
        assert!(text.contains("[machines]\nbox = \"user@box.example\"\nb2 = \"b2.example\"\n"));
        assert_eq!(find(&path, "b2").unwrap().target, "b2.example");
        put(&path, &m("box", "user@box.example")).unwrap();
        assert_eq!(
            fs::read_to_string(&path).unwrap(),
            text,
            "the same pair twice is one"
        );
        put(&path, &m("box", "other.example")).unwrap();
        assert_eq!(find(&path, "box").unwrap().target, "other.example");
        take(&path, "box").unwrap();
        take(&path, "box").unwrap();
        assert!(matches!(find(&path, "box"), Err(Error::NoMachine(_))));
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
                            ssh_config: None,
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
            assert!(matches!(check(name, target, None), Err(Error::Config(_))));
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

    #[test]
    fn machine_edits_preserve_update_models_and_usage_tables() {
        let path = dir("preserve").join("config.toml");
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        let initial = "[update]\nenabled = false\n[models]\ndays = 7\n[usage]\ndays = 30\n";
        fs::write(&path, initial).unwrap();
        put(&path, &check("box", "user@box.example", None).unwrap()).unwrap();
        let after = fs::read_to_string(&path).unwrap();
        assert!(after.contains("[update]"), "{after}");
        assert!(after.contains("enabled = false"), "{after}");
        assert!(after.contains("[models]"), "{after}");
        assert!(after.contains("[usage]"), "{after}");
        assert_eq!(find(&path, "box").unwrap().target, "user@box.example");
    }
}
