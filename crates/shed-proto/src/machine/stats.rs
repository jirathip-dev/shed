use std::collections::BTreeMap;

#[cfg(feature = "schema")]
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// `machine.stats` params.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
pub struct StatsParams {
    /// Add the kept samples taken after this time (unix seconds) as `history`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub since: Option<u64>,
    /// Add the processes using the most CPU and the most memory, this many of each.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub top: Option<u32>,
    /// Ask this machine, over its held link.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub machine: Option<String>,
}

/// One process, as `terminal.procs` and `machine.stats`'s `top` report it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
pub struct Proc {
    /// Its id.
    pub pid: i32,
    /// Its parent's id.
    pub ppid: i32,
    /// `terminal.procs`: how far below the terminal's own process it is.
    pub depth: u32,
    /// CPU used over its life, percent of one core.
    pub cpu_pct: u64,
    /// CPU time used over its life, ms; a share is the difference of two reads.
    #[serde(default)]
    pub cpu_ms: u64,
    /// Resident memory, MiB.
    pub rss_mb: u64,
    /// Seconds since it started.
    pub elapsed_s: u64,
    /// Its command line.
    pub command: String,
    /// `machine.stats`: the terminal whose process tree holds it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub terminal: Option<String>,
    /// `terminal.procs`: the agent's own process, not work it started.
    #[serde(default)]
    pub own: bool,
}

/// One sample of a machine's health.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
pub struct Sample {
    /// When it was taken, unix seconds.
    pub at: u64,
    /// The 1-minute load average divided by `cpus`.
    pub load_per_cpu: f64,
    /// Percent of memory not available.
    pub mem_pressure_pct: u64,
    /// macOS: the kernel's memory pressure level (`kern.memorystatus_vm_pressure_level`).
    pub mem_level: Option<MemLevel>,
    /// Memory available without swapping, MiB.
    #[serde(default)]
    pub mem_free_mb: u64,
    /// Physical memory, MiB.
    #[serde(default)]
    pub mem_total_mb: u64,
    /// Swap in use, MiB.
    pub swap_used_mb: u64,
    /// Pages swapped out since boot; the rate is the difference of two samples.
    #[serde(default)]
    pub swap_out_pages: u64,
    /// Free space on the volume of the state file, MiB.
    pub disk_free_mb: u64,
    /// The size of that volume, MiB.
    #[serde(default)]
    pub disk_total_mb: u64,
    /// Logical CPUs.
    pub cpus: u64,
    /// Seconds since boot.
    pub uptime_s: u64,
    /// Terminals by flow state: `starting`, `running`, `asleep`, `done`, `exited` and `gone`.
    pub terminals: BTreeMap<String, u64>,
}

/// The kernel's memory pressure level.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum MemLevel {
    /// No pressure.
    Normal,
    /// The kernel asks processes to free memory.
    Warn,
    /// The kernel is killing processes to free memory.
    Critical,
}

/// `machine.stats` result: a sample taken now, and the kept ones after `since`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
pub struct MachineStats {
    /// Now.
    #[serde(flatten)]
    pub now: Sample,
    /// The kept samples (one a minute, 24 h) after `since`, oldest first.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub history: Vec<Sample>,
    /// With `top`: the processes using the most CPU, most first.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub top_cpu: Vec<Proc>,
    /// With `top`: the processes using the most memory, most first.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub top_mem: Vec<Proc>,
}
