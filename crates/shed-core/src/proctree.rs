use std::collections::{BTreeMap, BTreeSet, HashMap, VecDeque};
use std::io;
use std::time::Duration;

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

/// macOS and other Unixes: runs `ps`.
#[cfg(not(target_os = "linux"))]
pub struct Ps;

#[cfg(not(target_os = "linux"))]
impl ProcessTable for Ps {
    fn list(&self) -> io::Result<Vec<ProcessInfo>> {
        let out = crate::runner::output(
            "ps",
            ["-A", "-o", "pid=,ppid=,pgid=,rss=,time=,etime=,stat="],
            &[("LC_ALL", "C")],
        )?;
        if !out.status.success() {
            return Err(io::Error::other(format!("ps failed: {}", out.status)));
        }
        Ok(String::from_utf8_lossy(&out.stdout)
            .lines()
            .filter_map(parse_ps)
            .collect())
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
    let pid = pid.to_string();
    let args = ["-o", "stat=,etime=,args=", "-p", &pid];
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
    let mut out = BTreeMap::new();
    for &p in pids {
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
    if pids.is_empty() {
        return BTreeMap::new();
    }
    let list: Vec<String> = pids.iter().map(i32::to_string).collect();
    let args = ["-o", "pid=,args=", "-p", &list.join(",")];
    let out = crate::runner::output("ps", args, &[("LC_ALL", "C")]);
    let text = out.map(|o| String::from_utf8_lossy(&o.stdout).into_owned());
    let text = text.unwrap_or_default();
    let row = |l: &str| {
        let (pid, args) = l.trim().split_once(' ')?;
        Some((pid.parse().ok()?, args.trim().to_owned()))
    };
    text.lines().filter_map(row).collect()
}

/// The platform's process table.
#[must_use]
pub fn system() -> impl ProcessTable {
    #[cfg(target_os = "linux")]
    return Procfs;
    #[cfg(not(target_os = "linux"))]
    return Ps;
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
    let mut children: HashMap<i32, Vec<usize>> = HashMap::new();
    let mut pids: BTreeSet<i32> = BTreeSet::new();
    let mut queue: VecDeque<i32> = VecDeque::new();
    for (idx, p) in procs.iter().enumerate() {
        if p.zombie {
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

fn signal_tree(root: i32, pids: &BTreeSet<i32>, sig: Signal) {
    for sig in [sig, Signal::CONT] {
        if let Some(group) = Pid::from_raw(root) {
            kill_process_group(group, sig).ok();
        }
        for pid in pids.iter().filter_map(|&p| Pid::from_raw(p)) {
            kill_process(pid, sig).ok();
        }
    }
}

fn live(table: &impl ProcessTable, root: i32, known: &BTreeSet<i32>) -> BTreeSet<i32> {
    match table.list() {
        Ok(procs) => tree(&procs, root, known).iter().map(|p| p.pid).collect(),
        Err(_) => Pid::from_raw(root)
            .filter(|&group| test_kill_process_group(group).is_ok())
            .map(|_| root)
            .into_iter()
            .collect(),
    }
}

fn any_still_alive(pids: &BTreeSet<i32>) -> bool {
    pids.iter()
        .filter_map(|&p| Pid::from_raw(p))
        .any(|p| test_kill_process(p).is_ok())
}

pub fn kill_tree(table: &impl ProcessTable, root: i32, grace: Duration, mut reap: impl FnMut()) {
    let mut known = live(table, root, &BTreeSet::new());
    signal_tree(root, &known, Signal::TERM);
    let started = crate::clock::now();
    let mut last_scan = started;
    let mut next = [Signal::HUP, Signal::KILL].into_iter();
    let mut deadline = started + Duration::from_millis(100);
    loop {
        reap();
        let now = crate::clock::now();
        let need_scan = known.is_empty()
            || !any_still_alive(&known)
            || now >= deadline
            || now.saturating_duration_since(last_scan) >= Duration::from_millis(100);
        if need_scan {
            last_scan = now;
            let current = live(table, root, &known);
            if current.is_empty() {
                return;
            }
            known.extend(current);
        }
        if now >= deadline {
            let Some(sig) = next.next() else { return };
            signal_tree(root, &known, sig);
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
