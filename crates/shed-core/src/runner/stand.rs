use std::collections::BTreeMap;
use std::ffi::OsString;
use std::fs::File;
use std::io;
use std::net::Shutdown;
use std::os::unix::net::UnixStream;
use std::os::unix::process::ExitStatusExt as _;
use std::path::PathBuf;
use std::process::ExitStatus;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use rustix::process::Signal;
use tokio::sync::watch;

use crate::host::{self, Host};
use crate::proctree::ProcessInfo;

const FIRST: i32 = 1 << 30;

/// Whether a [`Stand`] was killed.
#[derive(Clone, Default)]
pub struct Killed(Arc<watch::Sender<Option<i32>>>);

impl Killed {
    #[must_use]
    pub fn get(&self) -> bool {
        self.0.borrow().is_some()
    }

    /// Waits until it is.
    pub async fn told(&self) {
        self.0.subscribe().wait_for(Option::is_some).await.ok();
    }

    pub(super) fn kill(&self, signal: i32) {
        self.0.send_if_modified(|by| {
            let first = by.is_none();
            by.get_or_insert(signal);
            first
        });
    }
}

/// What a [`stand_in`] is run with.
pub struct Run {
    /// Its arguments.
    pub args: Vec<String>,
    /// Its input and output: a socket, or the terminal it runs in.
    pub line: UnixStream,
    /// Its error output.
    pub stderr: Option<File>,
    /// Set once it is killed; it is to end then.
    pub killed: Killed,
}

/// A program that runs on a thread of this process, in a host of its own, and gives its exit code.
pub type Stand = Arc<dyn Fn(Run) -> i32 + Send + Sync>;

#[derive(Default)]
pub(crate) struct Stands(Mutex<BTreeMap<String, Stand>>);

/// Makes `stand` what this thread's host runs as `program`: a path, a file name, or either with its first argument.
pub fn stand_in(program: &str, stand: Stand) {
    if let Some(host) = host::given() {
        let mut stands = host.stands().0.lock();
        let stands = stands.as_mut().map(|s| s.insert(program.to_owned(), stand));
        drop(stands);
    }
}

pub(super) struct Program {
    stand: Stand,
    host: Arc<Host>,
    cmd: Vec<String>,
    vars: BTreeMap<OsString, OsString>,
}

pub(super) fn found(cmd: Vec<OsString>, mut vars: BTreeMap<OsString, OsString>) -> Option<Program> {
    let host = host::given()?;
    let mut cmd = cmd.into_iter().peekable();
    if cmd.next_if(|c| c == "env").is_some() {
        while cmd.next_if(|c| c == "-u").is_some() {
            vars.remove(&cmd.next()?);
        }
    }
    let cmd: Vec<_> = cmd.map(|c| c.to_string_lossy().into_owned()).collect();
    let (program, first) = (cmd.first()?, cmd.get(1).map_or("", String::as_str));
    let file = program.rsplit('/').next().unwrap_or_default();
    let names = [program, file].map(|p| [p.to_owned(), format!("{p} {first}")]);
    let stand = {
        let stands = host
            .stands()
            .0
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        names
            .iter()
            .flatten()
            .find_map(|n| stands.get(n).cloned())?
    };
    Some(Program {
        stand,
        host,
        cmd,
        vars,
    })
}

struct Row {
    parent: i32,
    group: i32,
    cmd: String,
    born: Instant,
    killed: Killed,
    line: UnixStream,
}

#[derive(Default)]
struct Table {
    last: i32,
    rows: BTreeMap<i32, Row>,
    exits: BTreeMap<i32, watch::Receiver<Option<ExitStatus>>>,
    children: BTreeMap<i32, i32>,
}

fn table() -> MutexGuard<'static, Table> {
    static TABLE: Mutex<Table> = Mutex::new(Table {
        last: FIRST,
        rows: BTreeMap::new(),
        exits: BTreeMap::new(),
        children: BTreeMap::new(),
    });
    TABLE.lock().unwrap_or_else(PoisonError::into_inner)
}

struct Ends(i32, i32, watch::Sender<Option<ExitStatus>>);

impl Drop for Ends {
    fn drop(&mut self) {
        let row = table().rows.remove(&self.0);
        let by = row.as_ref().and_then(|r| *r.killed.0.borrow());
        if let Some(row) = row {
            row.line.shutdown(Shutdown::Both).ok();
        }
        let status = ExitStatus::from_raw(by.unwrap_or((self.1 & 0xff) << 8));
        self.2.send_replace(Some(status));
    }
}

impl Program {
    pub(super) fn start(
        self,
        cwd: PathBuf,
        line: UnixStream,
        stderr: Option<File>,
        leads: bool,
    ) -> io::Result<i32> {
        let tty = leads.then(|| line.try_clone()).transpose()?;
        let tty = tty.map(|t| File::from(std::os::fd::OwnedFd::from(t)));
        let parent = self.host.pid().unwrap_or_default();
        let (exit, exits) = watch::channel(None);
        let killed = Killed::default();
        let mut table = table();
        table.last += 1;
        let id = table.last;
        let group = table.rows.get(&parent).map(|p| p.group);
        let row = Row {
            parent,
            group: group.filter(|_| !leads).unwrap_or(id),
            cmd: self.cmd.join(" "),
            born: crate::clock::now(),
            killed: killed.clone(),
            line: line.try_clone()?,
        };
        table.rows.insert(id, row);
        table.exits.insert(id, exits);
        drop(table);
        let host = self.host.child((self.vars, cwd), id, tty);
        let run = Run {
            args: self.cmd.into_iter().skip(1).collect(),
            line,
            stderr,
            killed,
        };
        std::thread::spawn(move || {
            let mut ends = Ends(id, 101, exit);
            ends.1 = host::within(Some(host), || (self.stand)(run));
        });
        Ok(id)
    }
}

pub(crate) fn is(pid: i32) -> bool {
    pid > FIRST
}

pub(crate) fn exit(pid: i32) -> Option<watch::Receiver<Option<ExitStatus>>> {
    table().exits.get(&pid).cloned()
}

pub(crate) fn lives(pid: i32, group: bool) -> bool {
    let table = table();
    let in_group = || table.rows.values().any(|r| r.group == pid);
    if group {
        in_group()
    } else {
        table.rows.contains_key(&pid)
    }
}

pub(crate) fn signal(pid: i32, group: bool, signal: Signal) {
    if ![Signal::TERM, Signal::KILL, Signal::HUP, Signal::INT].contains(&signal) {
        return;
    }
    let table = table();
    let hit = |id: i32, row: &Row| if group { row.group == pid } else { id == pid };
    for (_, row) in table.rows.iter().filter(|(id, row)| hit(**id, row)) {
        row.killed.kill(signal.as_raw());
        row.line.shutdown(Shutdown::Both).ok();
    }
}

pub(crate) fn command(pid: i32) -> Option<(String, Duration)> {
    let table = table();
    let row = table.rows.get(&pid)?;
    Some((
        row.cmd.clone(),
        crate::clock::now().saturating_duration_since(row.born),
    ))
}

pub(crate) fn alone(pid: i32) -> bool {
    let table = table();
    let under = |mut id: i32| {
        while id != pid {
            match table.rows.get(&id) {
                Some(row) => id = row.parent,
                None => return false,
            }
        }
        true
    };
    is(pid) && !table.children.values().any(|p| under(*p))
}

pub(crate) fn join(procs: &mut Vec<ProcessInfo>) {
    let table = table();
    for p in procs.iter_mut() {
        p.ppid = table.children.get(&p.pid).copied().unwrap_or(p.ppid);
    }
    let now = crate::clock::now();
    procs.extend(table.rows.iter().map(|(pid, row)| ProcessInfo {
        pid: *pid,
        ppid: row.parent,
        pgid: row.group,
        rss_bytes: 0,
        cpu: Duration::ZERO,
        elapsed: now.saturating_duration_since(row.born),
        zombie: false,
    }));
}

/// A process the stand-in on this thread started, its child for as long as this lives.
pub struct Child(i32);

impl Child {
    /// `None` outside a stand-in.
    #[must_use]
    pub fn of(pid: Option<u32>) -> Option<Self> {
        let parent = host::given()?.pid()?;
        let pid = i32::try_from(pid?).ok()?;
        table().children.insert(pid, parent);
        Some(Self(pid))
    }
}

impl Drop for Child {
    fn drop(&mut self) {
        table().children.remove(&self.0);
    }
}
