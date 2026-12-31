use std::collections::BTreeMap;
use std::ffi::{OsStr, OsString};
use std::fs::File;
use std::io;
use std::net::Shutdown;
use std::os::fd::{AsFd as _, AsRawFd as _, BorrowedFd};
use std::os::unix::net::UnixStream;
use std::os::unix::process::ExitStatusExt as _;
use std::path::PathBuf;
use std::process::ExitStatus;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use rustix::event::{PollFd, PollFlags, Timespec};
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
    woken: UnixStream,
    terminal: bool,
}

/// What ends a [`Run::wait`]: input on what it reads or the end of it, its time, or its kill or its terminal's end.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Woke {
    Input,
    Late,
    End,
}

impl Run {
    /// Waits `within` for its end, and for input on `reads`: its line, or what it opened itself.
    #[must_use]
    pub fn wait(&self, reads: Option<BorrowedFd<'_>>, within: Duration) -> Woke {
        let hangs = PollFlags::HUP | PollFlags::ERR;
        let mut fds = vec![PollFd::new(&self.woken, hangs | PollFlags::IN)];
        let line = self.line.as_fd();
        let on_line = reads.is_some_and(|fd| fd.as_raw_fd() == line.as_raw_fd());
        let own = (self.terminal && !on_line).then_some(line);
        fds.extend(own.map(|fd| PollFd::from_borrowed_fd(fd, hangs)));
        fds.extend(reads.map(|fd| PollFd::from_borrowed_fd(fd, hangs | PollFlags::IN)));
        let within = Timespec::try_from(within).ok();
        let waited = rustix::event::poll(&mut fds, within.as_ref());
        let mut woke = fds.iter().map(PollFd::revents);
        let killed = woke.next().is_none_or(|k| !k.is_empty());
        let line = woke.next().filter(|_| self.terminal);
        match waited {
            Ok(0) => Woke::Late,
            _ if killed || line.is_some_and(|l| l.intersects(hangs)) => Woke::End,
            _ => Woke::Input,
        }
    }
}

/// A program that runs on a thread of this process, in a host of its own, and gives its exit code.
pub type Stand = Arc<dyn Fn(Run) -> i32 + Send + Sync>;

/// Whether a [`Stand`] can run with these arguments.
pub type Takes = fn(&[String]) -> bool;

#[derive(Default)]
pub(crate) struct Stands {
    by: Mutex<BTreeMap<String, (Takes, Stand)>>,
    real: AtomicBool,
}

/// Makes `stand` what this thread's host runs as `program`: a path, a file name, or either with its first argument.
pub fn stand_in(program: &str, stand: Stand) {
    stand_in_for(program, |_| true, stand);
}

/// [`stand_in`] for the calls whose arguments it `takes`; any other call starts the real program.
pub fn stand_in_for(program: &str, takes: Takes, stand: Stand) {
    if let Some(host) = host::given() {
        crate::lock(&host.stands().by).insert(program.to_owned(), (takes, stand));
    }
}

pub(crate) fn real(pid: i32) {
    if let Some(host) = host::given().filter(|_| !is(pid)) {
        host.stands().real.store(true, Ordering::Relaxed);
    }
}

pub(crate) fn none_real() -> bool {
    host::given().is_some_and(|host| !host.stands().real.load(Ordering::Relaxed))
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
        let set = |c: &OsString| Some(c.to_str()?.split_once('=')?.0.to_owned());
        while let Some(name) = cmd.peek().and_then(set) {
            let set = cmd.next()?.into_string().ok()?;
            vars.insert(name.clone().into(), set.get(name.len() + 1..)?.into());
        }
    }
    let cmd: Vec<_> = cmd.map(|c| c.to_string_lossy().into_owned()).collect();
    let (program, first) = (cmd.first()?, cmd.get(1).map_or("", String::as_str));
    let file = program.rsplit('/').next().unwrap_or_default();
    let names = [program, file].map(|p| [p.to_owned(), format!("{p} {first}")]);
    let stand = {
        let stands = crate::lock(&host.stands().by);
        let mut by_name = names.iter().flatten().filter_map(|n| stands.get(n));
        let args = cmd.get(1..).unwrap_or_default();
        by_name
            .find(|(takes, _)| takes(args))
            .map(|s| s.1.clone())?
    };
    Some(Program {
        stand,
        host,
        cmd,
        vars,
    })
}

pub(super) fn called<A: AsRef<OsStr>>(
    program: impl AsRef<OsStr>,
    args: &[A],
    envs: impl IntoIterator<Item = (OsString, OsString)>,
) -> Option<Program> {
    let mut vars = super::vars()?;
    vars.extend(envs);
    let args = args.iter().map(|a| a.as_ref().to_owned());
    let cmd = std::iter::once(program.as_ref().to_owned()).chain(args);
    found(cmd.collect(), vars)
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum As {
    Child,
    Leader,
    Terminal,
}

struct Row {
    parent: i32,
    group: i32,
    cmd: String,
    born: Instant,
    killed: Killed,
    line: UnixStream,
    wakes: UnixStream,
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
    crate::lock(&TABLE)
}

struct Ends(i32, i32, watch::Sender<Option<ExitStatus>>);

impl Drop for Ends {
    fn drop(&mut self) {
        let row = table().rows.remove(&self.0);
        let by = row.as_ref().and_then(|r| *r.killed.0.borrow());
        if let Some(row) = row {
            let shut = row.line.shutdown(Shutdown::Both);
            shut.and_then(|()| io::copy(&mut &row.line, &mut io::sink()))
                .ok();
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
        role: As,
    ) -> io::Result<i32> {
        let tty = (role == As::Terminal)
            .then(|| line.try_clone())
            .transpose()?;
        let tty = tty.map(|t| File::from(std::os::fd::OwnedFd::from(t)));
        let parent = self.host.pid().unwrap_or_default();
        let (exit, exits) = watch::channel(None);
        let killed = Killed::default();
        let (wakes, woken) = UnixStream::pair()?;
        let mut table = table();
        table.last += 1;
        let id = table.last;
        let group = table.rows.get(&parent).map(|p| p.group);
        let row = Row {
            parent,
            group: group.filter(|_| role == As::Child).unwrap_or(id),
            cmd: self.cmd.join(" "),
            born: crate::clock::now(),
            killed: killed.clone(),
            line: line.try_clone()?,
            wakes,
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
            woken,
            terminal: role == As::Terminal,
        };
        std::thread::spawn(move || {
            let mut ends = Ends(id, 101, exit);
            ends.1 = host::within(Some(Arc::clone(&host)), || (self.stand)(run));
            if let Some(tty) = host.tty() {
                rustix::io::retry_on_intr(|| rustix::termios::tcdrain(tty)).ok();
            }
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
        row.wakes.shutdown(Shutdown::Both).ok();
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

#[cfg(test)]
mod tests {
    use std::io::{BufRead as _, Read as _, Write as _};
    use std::path::Path;

    use super::super::sync::{run_timeout, talk_timeout};
    use super::super::{exec, output, over};
    use super::*;
    use crate::proctree::{ProcessTable as _, system};
    use crate::terminal::Terminal;

    const MINUTE: Duration = Duration::from_mins(1);

    fn on_a_host<T>(stand: Stand, f: impl FnOnce() -> T) -> T {
        let vars = [
            ("PATH".into(), "/usr/bin:/bin".into()),
            ("GONE".into(), "yes".into()),
        ];
        let host = Host::new(vars.into(), ("".into(), "/".into()), None);
        host::within(Some(host), || {
            let takes: Takes = |args| args.first().is_some_and(|a| a == "in");
            stand_in_for("echo", takes, stand);
            f()
        })
    }

    fn tells(mut run: Run, reads: bool) -> i32 {
        let mut heard = String::new();
        assert_eq!(run.wait(Some(run.line.as_fd()), MINUTE), Woke::Input);
        if reads {
            run.line.read_to_string(&mut heard).unwrap();
        }
        let host = host::given().unwrap();
        let var = |name: &str| host.vars().get(OsStr::new(name)).cloned();
        let vars = (var("SET"), var("GONE"));
        write!(run.line, "{:?} {heard} {vars:?}", run.args).unwrap();
        writeln!(run.stderr.unwrap(), "why").unwrap();
        3
    }

    #[test]
    fn every_way_to_run_a_program_takes_the_stand_in_for_the_calls_it_takes_alone() {
        every_way(true);
    }

    #[test]
    fn bug_1011_a_stand_in_that_ends_with_input_unread_gives_its_output_and_code() {
        every_way(false);
    }

    fn every_way(reads: bool) {
        let told = |heard: &str, vars: &str| {
            let heard = if reads { heard } else { "" };
            format!("[\"in\"] {heard} {vars}")
        };
        on_a_host(Arc::new(move |run| tells(run, reads)), || {
            let set = [("SET", "1")];
            let ran = [
                output("echo", ["in"], &set).unwrap(),
                run_timeout("/bin/echo", ["in"], None, &set, MINUTE).unwrap(),
            ];
            for ran in ran {
                let want = told("", "(Some(\"1\"), Some(\"yes\"))");
                assert_eq!(String::from_utf8(ran.stdout).unwrap(), want);
                assert_eq!((ran.stderr, ran.status.code()), (b"why\n".into(), Some(3)));
            }
            let talk = talk_timeout("echo", ["in"], None, &[], MINUTE, |to, _| {
                to.write_all(b"hi").unwrap();
            });
            let want = told("hi", "(None, Some(\"yes\"))");
            assert_eq!(talk.unwrap().1.stdout, want.as_bytes());
            let cmd = ["env", "-u", "GONE", "SET=a=b", "echo", "in"].map(str::to_owned);
            let none = BTreeMap::new();
            let ran = exec(&cmd, Path::new("/"), &none, b"hey".into(), MINUTE, 999);
            let runtime = tokio::runtime::Runtime::new().unwrap();
            let (status, out, err) = runtime.block_on(ran).unwrap();
            let want = told("hey", "(Some(\"a=b\"), None)");
            assert_eq!((out, err), (want.into_bytes(), b"why\n".into()));
            assert_eq!(status.code(), Some(3));
            let real = output("echo", ["out"], &[]).unwrap();
            let real = (real.stdout, real.status.code());
            assert_eq!(real, (b"out\n".into(), Some(0)));
        });
    }

    #[test]
    fn a_stand_in_past_its_limit_is_killed_and_told_so() {
        let (told, ended) = std::sync::mpsc::channel();
        let holds = move |run: Run| {
            told.send((run.wait(None, MINUTE), run.killed.get()))
                .unwrap();
            0
        };
        on_a_host(Arc::new(holds), || {
            let late = run_timeout("echo", ["in"], None, &[], Duration::from_millis(20));
            assert_eq!(late.unwrap_err().kind(), io::ErrorKind::TimedOut);
        });
        assert_eq!(ended.recv().unwrap(), (Woke::End, true));
    }

    #[test]
    fn a_wait_tells_input_from_a_late_end_and_from_a_terminal_that_is_gone() {
        let (told, woke) = std::sync::mpsc::channel();
        let waits = move |run: Run| {
            let line = File::from(std::os::fd::OwnedFd::from(run.line.try_clone().unwrap()));
            told.send(run.wait(None, Duration::from_millis(1))).unwrap();
            told.send(run.wait(Some(line.as_fd()), MINUTE)).unwrap();
            let mut typed = String::new();
            std::io::BufReader::new(line).read_line(&mut typed).unwrap();
            told.send(run.wait(None, MINUTE)).unwrap();
            i32::from(typed != "hi\n")
        };
        on_a_host(Arc::new(waits), || {
            let none: [(&str, &str); 0] = [];
            let size = crate::screen::Size { rows: 4, cols: 20 };
            let ran = Terminal::spawn(&["echo", "in"], Path::new("/"), none, size).unwrap();
            assert_eq!(woke.recv().unwrap(), Woke::Late);
            ran.write(b"hi\r").unwrap();
            assert_eq!(woke.recv().unwrap(), Woke::Input);
            drop(ran);
            assert_eq!(woke.recv().unwrap(), Woke::End);
        });
    }

    #[test]
    fn a_stand_in_that_ends_before_its_terminal_is_read_loses_no_output() {
        let says = |run: Run| i32::from(rustix::io::write(&run.line, b"last").is_err());
        on_a_host(Arc::new(says), || {
            let (mut pty, pts) = pty_process::blocking::open().unwrap();
            let program = found(vec!["echo".into(), "in".into()], [].into()).unwrap();
            let line = UnixStream::from(pts.as_fd().try_clone_to_owned().unwrap());
            let ran = program.start("/".into(), line, None, As::Terminal);
            let ended = exit(ran.unwrap()).unwrap();
            crate::clock::poll(Duration::from_millis(200), || ended.borrow().is_some());
            drop(pts);
            assert_eq!(pty.read(&mut [0; 9]).unwrap(), b"last".len());
        });
    }

    #[test]
    fn a_host_lists_its_stand_ins_alone_until_it_has_a_real_process() {
        let holds = |run: Run| i32::from(run.wait(None, MINUTE) != Woke::End);
        on_a_host(Arc::new(holds), || {
            let start = |arg: &str| {
                let (ours, theirs) = UnixStream::pair().unwrap();
                (ours, over("echo", [arg], theirs.into(), None).unwrap())
            };
            let (_line, mut ran) = start("in");
            let own = i32::try_from(std::process::id()).unwrap();
            let listed = || system().list().unwrap().into_iter().map(|p| p.pid);
            assert!(listed().all(is) && listed().any(|pid| pid == ran.id()));
            assert!(listed().all(|pid| pid != own));
            let (_line, mut real) = start("out");
            real.wait();
            assert!(listed().any(|pid| pid == own), "the system's own table");
            assert!(listed().any(|pid| pid == ran.id()));
            ran.kill();
            ran.wait();
        });
    }
}
