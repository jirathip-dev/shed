use std::collections::VecDeque;
use std::fs;
use std::path::{Path, PathBuf};

use shed_core::clock::unix_now;
#[cfg(any(not(target_os = "linux"), test))]
use shed_proto::MemLevel::{self, Critical, Normal, Warn};
use shed_proto::Sample;

const EVERY: u64 = 60;
const DAY: u64 = 86_400;
#[cfg(any(not(target_os = "linux"), test))]
const LEVELS: [Option<MemLevel>; 5] = [None, Some(Normal), Some(Warn), None, Some(Critical)];

fn stdout<A: AsRef<std::ffi::OsStr>>(program: &str, args: impl IntoIterator<Item = A>) -> String {
    shed_core::runner::output(program, args, &[])
        .map(|o| String::from_utf8_lossy(&o.stdout).into_owned())
        .unwrap_or_default()
}

#[must_use]
pub fn system(dir: &Path) -> Sample {
    let cpus =
        std::thread::available_parallelism().map_or(1, |n| u32::try_from(n.get()).unwrap_or(1));
    let probed = probe();
    let df = stdout("df", [Path::new("-Pk"), dir]);
    let kb = |column| {
        let line = df
            .lines()
            .nth(1)
            .and_then(|l| l.split_whitespace().nth(column));
        line.and_then(|v| v.parse::<u64>().ok()).unwrap_or(0)
    };
    Sample {
        at: unix_now(),
        load_per_cpu: probed.load_per_cpu / f64::from(cpus),
        disk_free_mb: kb(3) / 1024,
        disk_total_mb: kb(1) / 1024,
        cpus: cpus.into(),
        ..probed
    }
}

fn first<T: std::str::FromStr>(text: &str) -> Option<T> {
    text.split_whitespace()
        .next()?
        .trim_end_matches('.')
        .parse()
        .ok()
}

#[cfg(target_os = "linux")]
fn probe() -> Sample {
    let read = |p: &str| fs::read_to_string(p).unwrap_or_default();
    let (meminfo, vmstat) = (read("/proc/meminfo"), read("/proc/vmstat"));
    let kb = |key: &str| {
        let line = meminfo
            .lines()
            .find_map(|l| l.strip_prefix(key)?.strip_prefix(':'));
        line.and_then(first::<u64>).unwrap_or(0)
    };
    let total = kb("MemTotal").max(1);
    let free = kb("MemAvailable").min(total);
    let swap_out = vmstat
        .lines()
        .find_map(|l| first(l.strip_prefix("pswpout ")?));
    Sample {
        load_per_cpu: first(&read("/proc/loadavg")).unwrap_or(0.0),
        mem_pressure_pct: 100 - free * 100 / total,
        mem_free_mb: free / 1024,
        mem_total_mb: total / 1024,
        swap_used_mb: kb("SwapTotal").saturating_sub(kb("SwapFree")) / 1024,
        swap_out_pages: swap_out.unwrap_or(0),
        uptime_s: first(read("/proc/uptime").split('.').next().unwrap_or_default()).unwrap_or(0),
        ..Sample::default()
    }
}

#[cfg(not(target_os = "linux"))]
fn probe() -> Sample {
    let keys = [
        "vm.loadavg",
        "kern.memorystatus_level",
        "vm.swapusage",
        "kern.boottime",
        "hw.memsize",
        "kern.memorystatus_vm_pressure_level",
    ];
    parse_sysctl(
        &stdout("/usr/sbin/sysctl", std::iter::once("-n").chain(keys)),
        &stdout::<&str>("vm_stat", []),
        unix_now(),
    )
}

#[cfg(any(not(target_os = "linux"), test))]
fn parse_sysctl(text: &str, vm_stat: &str, now: u64) -> Sample {
    let mut lines = text.lines();
    let mut next = || lines.next().unwrap_or_default();
    let load = next()
        .split_whitespace()
        .nth(1)
        .and_then(|v| v.parse().ok());
    let free = next().trim().parse::<u64>().map_or(100, |f| f.min(100));
    let after = |line: &str, key: &str, end: char| {
        let value = line.split(key).nth(1)?.split(end).next()?;
        value.parse::<u64>().ok()
    };
    let swap = after(next(), "used = ", '.');
    let boot = after(next(), "sec = ", ',');
    let total = first::<u64>(next()).unwrap_or(0) >> 20;
    let swap_out = vm_stat
        .lines()
        .find_map(|l| first(l.strip_prefix("Swapouts:")?));
    Sample {
        load_per_cpu: load.unwrap_or(0.0),
        mem_pressure_pct: 100 - free,
        mem_level: first(next()).and_then(|i: usize| LEVELS.get(i).copied().flatten()),
        mem_free_mb: total * free / 100,
        mem_total_mb: total,
        swap_used_mb: swap.unwrap_or(0),
        swap_out_pages: swap_out.unwrap_or(0),
        uptime_s: boot.map_or(0, |b| now.saturating_sub(b)),
        ..Sample::default()
    }
}

pub struct Stats {
    samples: VecDeque<Sample>,
    path: PathBuf,
}

impl Stats {
    #[must_use]
    pub fn load(path: &Path) -> Self {
        let saved = fs::read(path).ok();
        Self {
            samples: saved
                .and_then(|b| serde_json::from_slice(&b).ok())
                .unwrap_or_default(),
            path: path.to_owned(),
        }
    }

    #[must_use]
    pub fn until_due(&self, now: u64) -> u64 {
        self.samples
            .back()
            .map_or(0, |s| (s.at + EVERY).saturating_sub(now))
    }

    pub fn push(&mut self, sample: Sample) {
        let cutoff = sample.at.saturating_sub(DAY);
        self.samples.push_back(sample);
        while self.samples.front().is_some_and(|s| s.at <= cutoff) {
            self.samples.pop_front();
        }
    }

    pub fn saving(&self) -> impl FnOnce() + Send + use<> {
        let (path, samples) = (self.path.clone(), self.samples.clone());
        move || {
            let tmp = path.with_extension("json.tmp");
            if serde_json::to_vec(&samples).is_ok_and(|b| fs::write(&tmp, b).is_ok()) {
                fs::rename(&tmp, &path).ok();
            }
        }
    }

    #[must_use]
    pub fn since(&self, since: u64) -> Vec<Sample> {
        self.samples
            .iter()
            .filter(|s| s.at > since)
            .cloned()
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_sample_a_minute_on_a_fake_clock_and_24_hours_kept() {
        let path = crate::temp_dir("stats").join("stats.json");
        let mut stats = Stats::load(&path);
        let t0 = 1_762_000_000;
        for now in (t0..t0 + 25 * 3600).step_by(10) {
            if stats.until_due(now) == 0 {
                stats.push(Sample {
                    at: now,
                    ..Sample::default()
                });
            }
        }
        let kept = stats.since(0);
        assert_eq!(kept.len(), 1_440);
        assert!(kept.windows(2).all(|w| w[1].at - w[0].at == 60));
        let last = kept[1_439].at;
        assert_eq!(last, t0 + 25 * 3600 - 60);
        assert_eq!(kept[0].at, last - 1_439 * 60);
        assert_eq!(stats.since(last - 600).len(), 10);
        stats.saving()();
        assert_eq!(Stats::load(&path).since(0), kept, "saved and loaded back");
    }

    #[test]
    fn parses_macos_sysctl() {
        let text = "{ 3.20 2.10 1.90 }\n58\ntotal = 2048.00M  used = 1024.50M  free = 1023.50M  (encrypted)\n\
                    { sec = 1762000000, usec = 5 } Thu Nov  6 10:00:00 2026\n34359738368\n";
        let vm_stat = "Pageouts:     781987.\nSwapins:     25171290.\nSwapouts:     34195107.\n";
        let sample = Sample {
            load_per_cpu: 3.2,
            mem_pressure_pct: 42,
            mem_free_mb: 19_005,
            mem_total_mb: 32_768,
            swap_used_mb: 1024,
            swap_out_pages: 34_195_107,
            uptime_s: 3600,
            ..Sample::default()
        };
        assert_eq!(parse_sysctl(text, vm_stat, 1_762_003_600), sample);
        assert_eq!(parse_sysctl("", "", 5), Sample::default());
        for (value, level) in [
            ("1", Some(MemLevel::Normal)),
            ("2", Some(MemLevel::Warn)),
            ("4", Some(MemLevel::Critical)),
            ("3", None),
        ] {
            let text = format!("{text}{value}\n");
            let parsed = parse_sysctl(&text, vm_stat, 1_762_003_600);
            assert_eq!(
                parsed,
                Sample {
                    mem_level: level,
                    ..sample.clone()
                }
            );
        }
    }
}
