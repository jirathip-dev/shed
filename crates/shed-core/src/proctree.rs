use std::collections::{BTreeMap, BTreeSet, HashMap, VecDeque};
use std::io;
#[cfg(any(not(target_os = "linux"), test))]
use std::sync::{Condvar, Mutex, PoisonError};
use std::time::Duration;

use crate::runner::stand;
use rustix::process::{
    Pid, Signal, kill_process, kill_process_group, test_kill_process, test_kill_process_group,
};

/// One live process, as the process table reports it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProcessInfo {
    /// Process id.
    pub pid: i32,
    /// Parent process id.
    pub ppid: i32,
    /// Process group id.
    pub pgid: i32,
    /// Resident memory in bytes.
    pub rss_bytes: u64,
    /// User plus system CPU time used so far.
    pub cpu: Duration,
    /// How long it has run.
    pub elapsed: Duration,
    /// Exited but not yet reaped.
    pub zombie: bool,
}

/// A source of the system's process list.
pub trait ProcessTable {
    fn list(&self) -> io::Result<Vec<ProcessInfo>>;

    fn under(&self, _root: i32) -> io::Result<Vec<ProcessInfo>> {
        self.list()
    }
}

struct System;

impl ProcessTable for System {
    fn list(&self) -> io::Result<Vec<ProcessInfo>> {
        #[cfg(target_os = "linux")]
        let mut procs = Procfs.list()?;
        #[cfg(not(target_os = "linux"))]
        let mut procs = Ps.list()?;
        stand::join(&mut procs);
        Ok(procs)
    }

    fn under(&self, root: i32) -> io::Result<Vec<ProcessInfo>> {
        if !stand::alone(root) {
            return self.list();
        }
        let mut procs = Vec::new();
        stand::join(&mut procs);
        Ok(procs)
    }
}

/// Linux: reads `/proc/<pid>/stat`.
#[cfg(target_os = "linux")]
pub struct Procfs;

#[cfg(target_os = "linux")]
impl ProcessTable for Procfs {
    fn list(&self) -> io::Result<Vec<ProcessInfo>> {
        let page = u64::try_from(rustix::param::page_size()).unwrap_or(4096);
        let ticks = rustix::param::clock_ticks_per_second().max(1);
        let uptime = std::fs::read_to_string("/proc/uptime")?;
        let up = uptime.split('.').next().and_then(|u| u.parse().ok());
        let up = up.unwrap_or(0);
        let mut out = Vec::new();
        for entry in std::fs::read_dir("/proc")? {
            let Ok(entry) = entry else { continue };
            if !entry
                .file_name()
                .to_string_lossy()
                .bytes()
                .all(|b| b.is_ascii_digit())
            {
                continue;
            }
            if let Ok(stat) = std::fs::read_to_string(entry.path().join("stat"))
                && let Some(p) = parse_stat(&stat, page, ticks, up)
            {
                out.push(p);
            }
        }
        Ok(out)
    }
}

#[cfg(any(target_os = "linux", test))]
fn parse_stat(stat: &str, page: u64, ticks: u64, up: u64) -> Option<ProcessInfo> {
    let (pid, rest) = stat.split_once(" (")?;
    let fields: Vec<&str> = rest.rsplit_once(") ")?.1.split(' ').collect();
    let num = |i: usize| fields.get(i).and_then(|f| f.parse::<u64>().ok());
    let cpu_ticks = num(11)? + num(12)?;
    Some(ProcessInfo {
        pid: pid.trim().parse().ok()?,
        ppid: fields.get(1)?.parse().ok()?,
        pgid: fields.get(2)?.parse().ok()?,
        rss_bytes: num(21)? * page,
        cpu: Duration::from_millis(cpu_ticks * 1000 / ticks),
        elapsed: Duration::from_secs(up.saturating_sub(num(19)? / ticks)),
        zombie: fields.first() == Some(&"Z"),
    })
}

/// macOS and other Unixes: runs `ps`, one for all who ask before it starts.
#[cfg(not(target_os = "linux"))]
pub struct Ps;

#[cfg(not(target_os = "linux"))]
fn ps() -> io::Result<Vec<ProcessInfo>> {
    let columns = "pid=,ppid=,pgid=,rss=,time=,etime=,stat=";
    let out = crate::runner::output("ps", ["-A", "-o", columns], &[("LC_ALL", "C")])?;
    if !out.status.success() {
        return Err(io::Error::other(format!("ps failed: {}", out.status)));
    }
    let said = String::from_utf8_lossy(&out.stdout);
    Ok(said.lines().filter_map(parse_ps).collect())
}

#[cfg(not(target_os = "linux"))]
impl ProcessTable for Ps {
    fn list(&self) -> io::Result<Vec<ProcessInfo>> {
        static SCANS: Shared<Vec<ProcessInfo>> = Shared::new();
        SCANS.get(|| crate::host::within(None, ps))
    }
}

#[cfg(any(not(target_os = "linux"), test))]
struct Shared<T>(Mutex<Scans<T>>, Condvar);

#[cfg(any(not(target_os = "linux"), test))]
struct Scans<T> {
    started: u64,
    done: u64,
    last: Option<Result<T, (io::ErrorKind, String)>>,
}

#[cfg(any(not(target_os = "linux"), test))]
impl<T: Clone> Shared<T> {
    const fn new() -> Self {
        let scans = Scans {
            started: 0,
            done: 0,
            last: None,
        };
        Self(Mutex::new(scans), Condvar::new())
    }

    fn get(&self, scan: impl Fn() -> io::Result<T>) -> io::Result<T> {
        let lock = || self.0.lock().unwrap_or_else(PoisonError::into_inner);
        let mut scans = lock();
        let mine = scans.started + 1;
        loop {
            if let Some(last) = scans.last.as_ref().filter(|_| scans.done >= mine) {
                return last
                    .clone()
                    .map_err(|(kind, why)| io::Error::new(kind, why));
            }
            if scans.started > scans.done {
                scans = self.1.wait(scans).unwrap_or_else(PoisonError::into_inner);
                continue;
            }
            scans.started += 1;
            drop(scans);
            let ran = scan().map_err(|e| (e.kind(), e.to_string()));
            scans = lock();
            (scans.done, scans.last) = (scans.started, Some(ran));
            self.1.notify_all();
        }
    }
}

#[cfg(any(not(target_os = "linux"), test))]
fn parse_ps(line: &str) -> Option<ProcessInfo> {
    let mut it = line.split_whitespace();
    let id = it.next()?;
    let parent = it.next()?;
    let group = it.next()?;
    let rss = it.next()?;
    let time = it.next()?;
    let etime = it.next()?;
    let stat = it.next()?;
    if it.next().is_some() {
        return None;
    }
    Some(ProcessInfo {
        pid: id.parse().ok()?,
        ppid: parent.parse().ok()?,
        pgid: group.parse().ok()?,
        rss_bytes: rss.parse::<u64>().ok()? * 1024,
        cpu: parse_cpu_time(time)?,
        elapsed: parse_cpu_time(etime)?,
        zombie: stat.starts_with('Z'),
    })
}

#[cfg(any(not(target_os = "linux"), test))]
fn parse_cpu_time(s: &str) -> Option<Duration> {
    let (days, clock) = s
        .split_once('-')
        .map_or(Some((0, s)), |(d, c)| Some((d.parse::<u64>().ok()?, c)))?;
    let (clock, frac) = clock.split_once('.').unwrap_or((clock, "0"));
    let mut secs = 0u64;
    for part in clock.split(':') {
        secs = secs * 60 + part.parse::<u64>().ok()?;
    }
    let digit = |b: u8| b.is_ascii_digit().then(|| u64::from(b - b'0'));
    let mut fb = frac.bytes();
    let tens = fb.next().map_or(Some(0), digit)?;
    let ones = fb.next().map_or(Some(0), digit)?;
    let centis = tens * 10 + ones;
    Some(Duration::from_secs(days * 86_400 + secs) + Duration::from_millis(centis * 10))
}

/// The command line of process `pid` and how long it has run; `None` once it has exited, reaped or not.
#[cfg(target_os = "linux")]
#[must_use]
pub fn command(pid: i32) -> Option<(String, Duration)> {
    if stand::is(pid) {
        return stand::command(pid);
    }
    let args = std::fs::read(format!("/proc/{pid}/cmdline")).ok()?;
    let args = String::from_utf8_lossy(&args).replace('\0', " ");
    let stat = std::fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
    let fields = stat.rsplit_once(") ")?.1;
    let started = fields.split(' ').nth(19)?.parse::<u64>().ok()?;
    let uptime = std::fs::read_to_string("/proc/uptime").ok()?;
    let up = uptime.split_once('.')?.0.parse::<u64>().ok()?;
    let ticks = rustix::param::clock_ticks_per_second().max(1);
    let age = Duration::from_secs(up.saturating_sub(started / ticks));
    let args = args.trim();
    (!args.is_empty()).then(|| (args.to_owned(), age))
}

/// The command line of process `pid` and how long it has run; `None` once it has exited, reaped or not.
#[cfg(not(target_os = "linux"))]
#[must_use]
pub fn command(pid: i32) -> Option<(String, Duration)> {
    if stand::is(pid) {
        return stand::command(pid);
    }
    let pid = pid.to_string();
    let args = ["-ww", "-o", "stat=,etime=,args=", "-p", &pid];
    let out = crate::runner::output("ps", args, &[("LC_ALL", "C")]).ok()?;
    let out = String::from_utf8_lossy(&out.stdout);
    let (stat, rest) = out.trim().split_once(' ')?;
    let (age, args) = rest.trim_start().split_once(' ')?;
    if stat.starts_with('Z') {
        return None;
    }
    Some((args.trim().to_owned(), parse_cpu_time(age)?))
}

/// The command lines of those of `pids` still alive.
#[cfg(target_os = "linux")]
#[must_use]
pub fn commands(pids: &[i32]) -> BTreeMap<i32, String> {
    let (mut out, pids) = stood_in(pids);
    for p in pids {
        if let Ok(args) = std::fs::read(format!("/proc/{p}/cmdline")) {
            let text = String::from_utf8_lossy(&args).replace('\0', " ");
            let trimmed = text.trim();
            if !trimmed.is_empty() {
                out.insert(p, trimmed.to_owned());
            }
        }
    }
    out
}

/// The command lines of those of `pids` still alive.
#[cfg(not(target_os = "linux"))]
#[must_use]
pub fn commands(pids: &[i32]) -> BTreeMap<i32, String> {
    let (mut all, pids) = stood_in(pids);
    if pids.is_empty() {
        return all;
    }
    let list: Vec<String> = pids.iter().map(i32::to_string).collect();
    let args = ["-ww", "-o", "pid=,stat=,args=", "-p", &list.join(",")];
    let out = crate::runner::output("ps", args, &[("LC_ALL", "C")]);
    let text = out.map(|o| String::from_utf8_lossy(&o.stdout).into_owned());
    let text = text.unwrap_or_default();
    let row = |l: &str| {
        let (pid, rest) = l.trim().split_once(' ')?;
        let (stat, args) = rest.trim_start().split_once(' ')?;
        (!stat.starts_with('Z')).then_some((pid.parse().ok()?, args.trim().to_owned()))
    };
    all.extend(text.lines().filter_map(row));
    all
}

fn stood_in(pids: &[i32]) -> (BTreeMap<i32, String>, Vec<i32>) {
    let (threads, pids): (Vec<i32>, _) = pids.iter().partition(|p| stand::is(**p));
    let named = |p: i32| Some((p, stand::command(p)?.0));
    (threads.into_iter().filter_map(named).collect(), pids)
}

/// The platform's process table.
#[must_use]
pub fn system() -> impl ProcessTable {
    System
}

/// A tree's summed resource use.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Usage {
    /// Live processes in the tree.
    pub processes: usize,
    /// Summed resident memory in bytes.
    pub rss_bytes: u64,
    /// Summed CPU time of the live processes.
    pub cpu: Duration,
}

#[must_use]
pub fn tree(procs: &[ProcessInfo], root: i32, known: &BTreeSet<i32>) -> Vec<ProcessInfo> {
    if terminal_pid(root).is_none() {
        return Vec::new();
    }
    let mut children: HashMap<i32, Vec<usize>> = HashMap::new();
    let mut pids: BTreeSet<i32> = BTreeSet::new();
    let mut queue: VecDeque<i32> = VecDeque::new();
    for (idx, p) in procs.iter().enumerate() {
        if p.zombie || terminal_pid(p.pid).is_none() {
            continue;
        }
        children.entry(p.ppid).or_default().push(idx);
        if (p.pid == root || p.pgid == root || known.contains(&p.pid)) && pids.insert(p.pid) {
            queue.push_back(p.pid);
        }
    }
    while let Some(parent) = queue.pop_front() {
        if let Some(kids) = children.get(&parent) {
            for &idx in kids {
                if let Some(child) = procs.get(idx)
                    && pids.insert(child.pid)
                {
                    queue.push_back(child.pid);
                }
            }
        }
    }
    procs
        .iter()
        .filter(|p| !p.zombie && pids.contains(&p.pid))
        .cloned()
        .collect()
}

/// Sums the resource use of `procs`.
#[must_use]
pub fn usage(procs: &[ProcessInfo]) -> Usage {
    Usage {
        processes: procs.len(),
        rss_bytes: procs.iter().map(|p| p.rss_bytes).sum(),
        cpu: procs.iter().map(|p| p.cpu).sum(),
    }
}

/// `raw` as the leader of a terminal, unless it is none (0, 1, negative).
#[must_use]
pub fn terminal_pid(raw: i32) -> Option<Pid> {
    match raw {
        2.. => Pid::from_raw(raw),
        _ => None,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Target {
    Group(Pid),
    Process(Pid),
}

trait Signals {
    fn alive(&self, target: Target) -> bool;
    fn gone(&self, _: Target) -> bool {
        false
    }
    fn send(&self, target: Target, signal: Signal);
}

struct SystemSignals;

impl Target {
    fn thread(self) -> Option<(i32, bool)> {
        let (pid, group) = match self {
            Self::Group(pid) => (pid, true),
            Self::Process(pid) => (pid, false),
        };
        let pid = pid.as_raw_nonzero().get();
        stand::is(pid).then_some((pid, group))
    }
}

impl Signals for SystemSignals {
    fn alive(&self, target: Target) -> bool {
        if let Some((pid, group)) = target.thread() {
            return stand::lives(pid, group);
        }
        match target {
            Target::Group(pid) => test_kill_process_group(pid).is_ok(),
            Target::Process(pid) => test_kill_process(pid).is_ok(),
        }
    }

    fn gone(&self, target: Target) -> bool {
        if let Some((pid, group)) = target.thread() {
            return !stand::lives(pid, group);
        }
        let found = match target {
            Target::Group(pid) => test_kill_process_group(pid),
            Target::Process(pid) => test_kill_process(pid),
        };
        found == Err(rustix::io::Errno::SRCH)
    }

    fn send(&self, target: Target, signal: Signal) {
        if let Some((pid, group)) = target.thread() {
            return stand::signal(pid, group, signal);
        }
        match target {
            Target::Group(pid) => kill_process_group(pid, signal),
            Target::Process(pid) => kill_process(pid, signal),
        }
        .ok();
    }
}

fn members(pids: &BTreeSet<i32>) -> impl Iterator<Item = Target> {
    pids.iter()
        .filter_map(|&raw| terminal_pid(raw).map(Target::Process))
}

fn none_left(signals: &impl Signals, root: Pid, known: &BTreeSet<i32>) -> bool {
    let mut all = members(known).chain([Target::Process(root), Target::Group(root)]);
    all.all(|target| signals.gone(target))
}

/// Ends the process group `root` leads at once.
pub fn kill_group(root: i32) {
    if let Some(root) = terminal_pid(root) {
        SystemSignals.send(Target::Group(root), Signal::KILL);
    }
}

/// Whether nothing of `root`'s tree is left, told without a look at every process; `false`: look.
#[must_use]
pub fn gone(root: i32) -> bool {
    terminal_pid(root).is_some_and(|root| none_left(&SystemSignals, root, &BTreeSet::new()))
}

fn signal_tree(signals: &impl Signals, root: Pid, pids: &BTreeSet<i32>, sig: Signal) {
    for sig in [sig, Signal::CONT] {
        signals.send(Target::Group(root), sig);
        for target in members(pids) {
            signals.send(target, sig);
        }
    }
}

fn live(
    table: &impl ProcessTable,
    root: Pid,
    known: &BTreeSet<i32>,
    signals: &impl Signals,
) -> BTreeSet<i32> {
    let raw = root.as_raw_nonzero().get();
    match table.under(raw) {
        Ok(procs) => tree(&procs, raw, known).iter().map(|p| p.pid).collect(),
        Err(_) if signals.alive(Target::Group(root)) => BTreeSet::from([raw]),
        Err(_) => BTreeSet::new(),
    }
}

/// Stop a terminal tree. Reserved and invalid process identities are ignored.
pub fn kill_tree(table: &impl ProcessTable, root: i32, grace: Duration, reap: impl FnMut()) {
    terminate(table, root, grace, reap, &SystemSignals);
}

fn terminate(
    table: &impl ProcessTable,
    root: i32,
    grace: Duration,
    mut reap: impl FnMut(),
    signals: &impl Signals,
) {
    let Some(root) = terminal_pid(root) else {
        return;
    };
    if none_left(signals, root, &BTreeSet::new()) {
        return reap();
    }
    let mut known = live(table, root, &BTreeSet::new(), signals);
    signal_tree(signals, root, &known, Signal::TERM);
    let started = crate::clock::now();
    let mut last_scan = started;
    let mut next = [Signal::HUP, Signal::KILL].into_iter();
    let mut deadline = started + Duration::from_millis(100);
    loop {
        reap();
        let now = crate::clock::now();
        let need_scan = known.is_empty()
            || !members(&known).any(|p| signals.alive(p))
            || now >= deadline
            || now.saturating_duration_since(last_scan) >= Duration::from_millis(100);
        if need_scan {
            if none_left(signals, root, &known) {
                return;
            }
            last_scan = now;
            let current = live(table, root, &known, signals);
            if current.is_empty() {
                return;
            }
            known.extend(current);
        }
        if now >= deadline {
            let Some(sig) = next.next() else { return };
            signal_tree(signals, root, &known, sig);
            deadline = started + grace + Duration::from_secs(u64::from(sig == Signal::KILL));
        }
        crate::clock::sleep(Duration::from_millis(20));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(id: i32, parent: i32, group: i32) -> ProcessInfo {
        ProcessInfo {
            pid: id,
            ppid: parent,
            pgid: group,
            rss_bytes: 1024,
            cpu: Duration::from_millis(10),
            elapsed: Duration::from_secs(1),
            zombie: false,
        }
    }

    #[test]
    fn those_who_ask_during_a_scan_share_the_next_one() {
        let (shared, scans) = (Shared::new(), Mutex::new(0));
        let (tx, held) = std::sync::mpsc::channel::<()>();
        let held = Mutex::new(held);
        let scan = || {
            let n = {
                let mut scans = scans.lock().unwrap();
                *scans += 1;
                *scans
            };
            if n == 1 {
                held.lock().unwrap().recv().unwrap();
            }
            if n == 3 {
                Err(io::ErrorKind::NotFound.into())
            } else {
                Ok(n)
            }
        };
        let started =
            |n| crate::clock::poll(crate::clock::PATIENCE, || *scans.lock().unwrap() == n);
        std::thread::scope(|s| {
            let first = s.spawn(|| shared.get(scan));
            assert!(started(1));
            let mine = shared.0.lock().unwrap().started + 1;
            let late: Vec<_> = (0..8).map(|_| s.spawn(|| shared.get(scan))).collect();
            assert_eq!(mine, 2);
            crate::clock::sleep(Duration::from_millis(50));
            tx.send(()).unwrap();
            assert_eq!(first.join().unwrap().unwrap(), 1);
            for late in late {
                assert_eq!(late.join().unwrap().unwrap(), 2, "none gets the older scan");
            }
        });
        let e = shared.get(scan).unwrap_err();
        assert_eq!(e.kind(), io::ErrorKind::NotFound);
        assert_eq!(shared.get(scan).unwrap(), 4, "a failed scan is not kept");
    }

    #[derive(Default)]
    struct Recorder {
        scans: std::cell::Cell<usize>,
        probes: std::cell::RefCell<Vec<Target>>,
        sent: std::cell::RefCell<Vec<(Target, Signal)>>,
    }

    impl ProcessTable for Recorder {
        fn list(&self) -> io::Result<Vec<ProcessInfo>> {
            self.scans.set(self.scans.get() + 1);
            Err(io::ErrorKind::PermissionDenied.into())
        }
    }

    impl Signals for Recorder {
        fn alive(&self, target: Target) -> bool {
            self.probes.borrow_mut().push(target);
            self.probes.borrow().len() == 1
        }

        fn send(&self, target: Target, signal: Signal) {
            self.sent.borrow_mut().push((target, signal));
        }
    }

    #[test]
    fn bug_860_invalid_roots_never_select_a_tree() {
        let known = BTreeSet::from([25]);
        for root in [i32::MIN, -42, -1, 0, 1] {
            let table = [p(root, 0, root), p(24, root, root), p(25, 2, 25)];
            assert!(tree(&table, root, &known).is_empty());
        }
    }

    #[test]
    fn bug_860_rejects_invalid_roots_before_any_process_operation() {
        for root in [i32::MIN, -42, -1, 0, 1] {
            let fake = Recorder::default();
            let mut reaps = 0;
            terminate(&fake, root, Duration::ZERO, || reaps += 1, &fake);
            assert_eq!((fake.scans.get(), reaps), (0, 0));
            assert!(fake.probes.borrow().is_empty());
            assert!(fake.sent.borrow().is_empty());
        }
        assert!(terminal_pid(2).is_some());
    }

    #[test]
    fn bug_860_skips_malformed_members_and_their_descendants() -> Result<(), &'static str> {
        let known = BTreeSet::from([i32::MIN, -5, -1, 0, 1, 21]);
        let mut table = vec![p(20, 1, 20), p(21, 20, 21), p(22, 1, 22)];
        table.extend(
            known
                .iter()
                .filter(|&&pid| pid <= 1)
                .map(|&pid| p(pid, 20, 20)),
        );
        assert_eq!(tree(&table, 20, &known), [p(20, 1, 20), p(21, 20, 21)]);
        let fake = Recorder::default();
        let group = terminal_pid(20).ok_or("valid PID rejected")?;
        let child = terminal_pid(21).ok_or("valid PID rejected")?;
        signal_tree(&fake, group, &known, Signal::TERM);
        assert_eq!(
            *fake.sent.borrow(),
            [
                (Target::Group(group), Signal::TERM),
                (Target::Process(child), Signal::TERM),
                (Target::Group(group), Signal::CONT),
                (Target::Process(child), Signal::CONT),
            ]
        );
        Ok(())
    }

    #[test]
    fn bug_860_keeps_the_valid_group_fallback_when_the_table_fails() -> Result<(), &'static str> {
        let fake = Recorder::default();
        terminate(&fake, 31, Duration::ZERO, || {}, &fake);
        let pid = terminal_pid(31).ok_or("valid PID rejected")?;
        assert_eq!(fake.scans.get(), 2);
        assert_eq!(
            *fake.probes.borrow(),
            [Target::Group(pid), Target::Process(pid), Target::Group(pid)]
        );
        assert_eq!(
            *fake.sent.borrow(),
            [
                (Target::Group(pid), Signal::TERM),
                (Target::Process(pid), Signal::TERM),
                (Target::Group(pid), Signal::CONT),
                (Target::Process(pid), Signal::CONT),
            ]
        );
        Ok(())
    }

    struct Dead(Recorder);

    impl Signals for Dead {
        fn alive(&self, _: Target) -> bool {
            false
        }

        fn gone(&self, target: Target) -> bool {
            self.0.probes.borrow_mut().push(target);
            self.0.scans.get() > 0
        }

        fn send(&self, target: Target, signal: Signal) {
            self.0.send(target, signal);
        }
    }

    impl ProcessTable for Dead {
        fn list(&self) -> io::Result<Vec<ProcessInfo>> {
            self.0.scans.set(self.0.scans.get() + 1);
            Ok(vec![p(31, 1, 31), p(32, 31, 32)])
        }
    }

    #[test]
    fn a_tree_whose_every_process_is_gone_is_not_looked_for_again() {
        let fake = Dead(Recorder::default());
        let mut reaps = 0;
        terminate(&fake, 31, Duration::ZERO, || reaps += 1, &fake);
        assert_eq!((fake.0.scans.get(), reaps), (1, 1));
        let last = fake.0.probes.borrow();
        let known = [31, 32, 31].map(|n| Target::Process(terminal_pid(n).unwrap()));
        assert_eq!(last[1..4], known, "each known one, then the root");
        assert_eq!(last[4..], [Target::Group(terminal_pid(31).unwrap())]);
        drop(last);
        terminate(&fake, 31, Duration::ZERO, || reaps += 1, &fake);
        assert_eq!((fake.0.scans.get(), reaps), (1, 2), "none at all");
    }

    #[test]
    fn only_a_process_and_group_that_do_not_exist_are_gone() {
        let mut child = crate::runner::detached(std::path::Path::new("sleep"), ["900"]).unwrap();
        let pid = i32::try_from(child.id()).unwrap();
        assert!(!gone(pid) && !gone(1) && !gone(0) && !gone(-1));
        child.kill().unwrap();
        child.wait().unwrap();
        assert!(gone(pid));
    }

    #[derive(Default)]
    struct Deaf(std::cell::RefCell<Vec<(Signal, std::time::Instant)>>);

    impl ProcessTable for Deaf {
        fn list(&self) -> io::Result<Vec<ProcessInfo>> {
            Ok(vec![p(31, 1, 31)])
        }
    }

    impl Signals for Deaf {
        fn alive(&self, _: Target) -> bool {
            true
        }

        fn send(&self, _: Target, signal: Signal) {
            let mut sent = self.0.borrow_mut();
            if signal != Signal::CONT && sent.last().is_none_or(|(last, _)| *last != signal) {
                sent.push((signal, crate::clock::now()));
            }
        }
    }

    #[test]
    fn a_program_has_100_ms_after_sigterm_before_the_hangup_and_the_grace_before_sigkill() {
        let deaf = Deaf::default();
        let grace = Duration::from_millis(300);
        terminate(&deaf, 31, grace, || {}, &deaf);
        let sent = deaf.0.into_inner();
        let [(term, at), (hup, hung_up), (kill, killed)] = sent[..] else {
            panic!("sent {sent:?}");
        };
        assert_eq!([term, hup, kill], [Signal::TERM, Signal::HUP, Signal::KILL]);
        assert!(hung_up - at >= Duration::from_millis(100), "{sent:?}");
        assert!(killed - at >= grace, "{sent:?}");
    }

    #[test]
    fn tree_takes_the_group_descendants_and_known_orphans() {
        let procs = [
            p(1, 0, 1),
            p(10, 1, 10),
            p(11, 10, 10),
            p(12, 11, 12),
            p(13, 1, 13),
            p(14, 1, 14),
            p(15, 14, 15),
        ];
        let pids = |known: &[i32]| -> Vec<i32> {
            tree(&procs, 10, &known.iter().copied().collect())
                .iter()
                .map(|p| p.pid)
                .collect()
        };
        assert_eq!(pids(&[]), [10, 11, 12]);
        assert_eq!(pids(&[14]), [10, 11, 12, 14, 15]);
        let mut zombie = procs.to_vec();
        zombie[2].zombie = true;
        assert_eq!(tree(&zombie, 10, &BTreeSet::new()).len(), 1);
        assert_eq!(
            usage(&procs[1..3]),
            Usage {
                processes: 2,
                rss_bytes: 2048,
                cpu: Duration::from_millis(20)
            }
        );
    }

    #[test]
    fn an_exited_child_not_yet_reaped_has_no_command() {
        let mut child = crate::runner::detached(std::path::Path::new("sleep"), ["900"]).unwrap();
        let pid = Pid::from_raw(i32::try_from(child.id()).unwrap()).unwrap();
        let execed = || command(pid.as_raw_nonzero().get()).is_some();
        assert!(crate::clock::poll(crate::clock::PATIENCE, execed));
        kill_process(pid, Signal::KILL).unwrap();
        let exited =
            rustix::process::WaitIdOptions::EXITED | rustix::process::WaitIdOptions::NOWAIT;
        rustix::process::waitid(rustix::process::WaitId::Pid(pid), exited).unwrap();
        assert_eq!(command(pid.as_raw_nonzero().get()), None);
        assert_eq!(commands(&[pid.as_raw_nonzero().get()]), BTreeMap::new());
        child.wait().unwrap();
    }

    #[test]
    fn parses_proc_stat() {
        let stat = "42 (a b) c) S 7 42 42 0 -1 0 0 0 0 0 150 50 0 0 20 0 1 0 100 1000 3 18446744073709551615";
        let info = parse_stat(stat, 4096, 100, 31);
        assert_eq!(
            info,
            Some(ProcessInfo {
                pid: 42,
                ppid: 7,
                pgid: 42,
                rss_bytes: 3 * 4096,
                cpu: Duration::from_secs(2),
                elapsed: Duration::from_secs(30),
                zombie: false
            })
        );
    }

    #[test]
    fn parses_ps_lines() {
        let info = parse_ps("  42     7    42   1500   0:01.50 01:05 Ss+");
        assert_eq!(
            info,
            Some(ProcessInfo {
                pid: 42,
                ppid: 7,
                pgid: 42,
                rss_bytes: 1500 * 1024,
                cpu: Duration::from_millis(1500),
                elapsed: Duration::from_secs(65),
                zombie: false
            })
        );
        assert_eq!(
            parse_ps("1 0 1 0 0:00.00 00:01 Z").map(|p| p.zombie),
            Some(true)
        );
        assert_eq!(parse_cpu_time("01:02:03"), Some(Duration::from_secs(3723)));
        assert_eq!(
            parse_cpu_time("2-00:00:01"),
            Some(Duration::from_secs(172_801))
        );
        assert_eq!(parse_ps("garbage"), None);
    }
}
