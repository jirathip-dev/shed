use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;

use shed_host::{clock, runner::one_at_a_time};

/// `/proc/locks` comes a page at a time: a lock let go between two pages can hide one still held.
#[cfg(target_os = "linux")]
pub const PAGED_READS: usize = 5;

pub struct Detached(PathBuf);

impl Detached {
    pub fn guard(dir: &Path) -> Self {
        Self(dir.to_owned())
    }

    pub fn pids(&self) -> Vec<u32> {
        let Ok(shed) = Path::new(crate::SHED).canonicalize() else {
            return Vec::new();
        };
        let mut pids: Vec<u32> = [
            ("state.lock", "shed.sock"),
            (
                "Library/Application Support/shed/state.lock",
                "Library/Caches/shed/shed.sock",
            ),
            (".local/state/shed/state.lock", "shed.sock"),
        ]
        .iter()
        .filter_map(|(lock, socket)| {
            let lock = self.0.join(lock).canonicalize().ok()?;
            Some(holders(&lock, &self.0.join(socket)))
        })
        .flatten()
        .filter(|pid| *pid > 1 && runs(*pid, &shed))
        .collect();
        pids.sort_unstable();
        pids.dedup();
        pids
    }
}

#[cfg(target_os = "linux")]
fn holders(lock: &Path, _socket: &Path) -> Vec<u32> {
    let mut reads = (0..PAGED_READS).map(|_| listed(lock));
    reads.find(|pids| !pids.is_empty()).unwrap_or_default()
}

#[cfg(target_os = "linux")]
fn listed(lock: &Path) -> Vec<u32> {
    use std::os::unix::fs::MetadataExt;
    let (Ok(meta), Ok(locks)) = (
        std::fs::metadata(lock),
        std::fs::read_to_string("/proc/locks"),
    ) else {
        return Vec::new();
    };
    let inode = format!(":{}", meta.ino());
    locks
        .lines()
        .filter_map(|line| {
            let fields: Vec<&str> = line.split_whitespace().collect();
            match fields.as_slice() {
                [_, "FLOCK", _, "WRITE", pid, id, ..] if id.ends_with(&inode) => pid.parse().ok(),
                _ => None,
            }
        })
        .filter(|pid| {
            std::fs::read_dir(format!("/proc/{pid}/fd")).is_ok_and(|fds| {
                fds.flatten()
                    .any(|fd| std::fs::read_link(fd.path()).is_ok_and(|target| target == lock))
            })
        })
        .collect()
}

#[cfg(target_os = "linux")]
fn runs(pid: u32, shed: &Path) -> bool {
    std::fs::read_link(format!("/proc/{pid}/exe")).is_ok_and(|exe| exe == shed)
}

#[cfg(not(target_os = "linux"))]
fn lsof(args: &[&str], path: Option<&Path>) -> String {
    let mut lsof = Command::new("/usr/sbin/lsof");
    lsof.args(["-a", "-c", "shed"])
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    if let Some(path) = path {
        lsof.arg("--").arg(path);
    }
    one_at_a_time(|| lsof.spawn())
        .and_then(std::process::Child::wait_with_output)
        .map(|out| String::from_utf8_lossy(&out.stdout).into_owned())
        .unwrap_or_default()
}

#[cfg(not(target_os = "linux"))]
fn holders(lock: &Path, socket: &Path) -> Vec<u32> {
    let Ok(socket) = socket.canonicalize() else {
        return Vec::new();
    };
    let serving: Vec<u32> = lsof(&["-F", "p"], Some(&socket))
        .lines()
        .filter_map(|line| line.strip_prefix('p')?.parse().ok())
        .collect();
    let mut pids = Vec::new();
    let mut pid = None;
    for line in lsof(&["-F", "pa"], Some(lock)).lines() {
        if let Some(n) = line.strip_prefix('p') {
            pid = n.parse::<u32>().ok();
        } else if matches!(line, "aw" | "au")
            && let Some(pid) = pid
            && serving.contains(&pid)
        {
            pids.push(pid);
        }
    }
    pids
}

#[cfg(not(target_os = "linux"))]
fn runs(pid: u32, shed: &Path) -> bool {
    lsof(&["-p", &pid.to_string(), "-d", "txt", "-F", "n"], None)
        .lines()
        .find_map(|line| line.strip_prefix('n'))
        .and_then(|exe| Path::new(exe).canonicalize().ok())
        .is_some_and(|exe| exe == shed)
}

fn signal(pid: u32, flag: &str) -> bool {
    let mut kill = Command::new("kill");
    kill.arg(flag).arg(pid.to_string()).stderr(Stdio::null());
    one_at_a_time(|| kill.status()).is_ok_and(|status| status.success())
}

impl Drop for Detached {
    fn drop(&mut self) {
        for pid in self.pids() {
            signal(pid, "-TERM");
            if !clock::poll(Duration::from_secs(3), || !signal(pid, "-0"))
                && self.pids().contains(&pid)
            {
                signal(pid, "-KILL");
                clock::poll(Duration::from_secs(3), || !signal(pid, "-0"));
            }
        }
    }
}
