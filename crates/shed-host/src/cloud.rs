use std::fmt::Write as _;
use std::path::PathBuf;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use sha2::{Digest as _, Sha256};
use shed_cloud::{Cloud, CloudError, Limits, Provider as CloudProvider};
use shed_core::clock;
use shed_proto::{CloudPlace, CloudWorkspace, Provider, TerminalInfo};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CloudOrder {
    pub provider_name: String,
    pub machine_id: String,
    pub vm_name: String,
    pub vm_key: String,
    pub workspace: CloudWorkspace,
    pub workdir: PathBuf,
    pub proxy_socket: PathBuf,
    pub proxy_secret: String,
    pub ledger_dir: PathBuf,
    pub bin: PathBuf,
    pub api_key: Option<String>,
    pub size: String,
    pub ttl_secs: u64,
    pub max_machines: usize,
}

impl CloudOrder {
    pub fn open_cloud(&self) -> Result<Cloud<Box<dyn CloudProvider>>, CloudError> {
        let limits = Limits {
            size: self.size.clone(),
            ttl: Duration::from_secs(self.ttl_secs),
            max_machines: self.max_machines,
        };
        shed_cloud::open_cloud(
            &self.ledger_dir,
            &self.provider_name,
            self.bin.clone(),
            self.api_key.clone(),
            limits,
            clock::unix_now,
        )
    }
}

/// The key of run `id`'s VM: letters, digits and dashes, and another one for each id.
#[must_use]
pub fn vm_key(id: &str) -> String {
    let plain = |b: u8| b.is_ascii_alphanumeric() || b == b'-';
    if (1..=40).contains(&id.len()) && id.bytes().all(plain) {
        return format!("shed-{id}");
    }
    let hash = Sha256::digest(id.as_bytes());
    hash.iter()
        .take(16)
        .fold(String::from("shedid-"), |mut key, b| {
            write!(key, "{b:02x}").ok();
            key
        })
}

/// What a lane's last report starts with when it is about its VM.
pub const TOLD: &str = "cloud: ";

/// What a closed VM leaves to tell its owner.
#[must_use]
pub fn told(closed: Result<Vec<String>, CloudError>) -> Option<String> {
    let notes = closed.unwrap_or_else(|e| vec![e.to_string()]);
    (!notes.is_empty()).then(|| format!("{TOLD}{}", notes.join("; ")))
}

/// The record of a cloud run's agent; an effort is the error when the agent takes none.
pub fn vm_record(record: Provider, effort: Option<&str>) -> Result<Provider, String> {
    let record = record.on_vm();
    let none = record.capabilities.effort == Some(false) && record.effort_args.is_empty();
    match effort.filter(|_| none) {
        Some(effort) => Err(format!("{} takes no effort {effort}", record.id)),
        None => Ok(record),
    }
}

#[must_use]
pub fn vm_agent(record: &Provider) -> Vec<String> {
    let vm = record.proxy.as_ref().and_then(|p| p.vm.as_ref());
    let cmd = vm.map(|v| v.cmd.clone()).unwrap_or_default();
    if cmd.is_empty() {
        vec![record.id.clone()]
    } else {
        cmd
    }
}

/// Whether `info` is a lane on a cloud VM.
#[must_use]
pub fn on_vm(info: &TerminalInfo) -> bool {
    (info.cloud.as_ref()).is_some_and(|c| c.place == CloudPlace::Cloud)
}

#[cfg(test)]
mod tests {
    use super::vm_key;

    #[test]
    fn each_run_id_has_a_vm_key_of_its_own() {
        let long = "a".repeat(63);
        let ids = [
            "a-b",
            "a.b",
            "a_b",
            &long,
            &format!("{long}1"),
            &format!("{long}2"),
        ];
        let keys: std::collections::BTreeSet<_> = ids.iter().map(|id| vm_key(id)).collect();
        assert_eq!(keys.len(), ids.len(), "{keys:?}");
        assert!(keys.contains("shed-a-b"), "{keys:?}");
        let fits =
            |k: &String| k.len() <= 60 && k.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-');
        assert!(keys.iter().all(fits), "{keys:?}");
    }
}
