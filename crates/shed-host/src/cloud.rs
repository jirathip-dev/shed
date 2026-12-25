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

/// What a closed VM leaves: a note for its owner, and whether the branch has all its commits.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Closed {
    pub told: Option<String>,
    pub landed: bool,
}

impl Closed {
    /// One that did not tell whether its commits landed.
    #[must_use]
    pub fn failed(why: String) -> Self {
        Self {
            told: Some(why),
            landed: false,
        }
    }
}

/// Closes the VM of `key`: its commits come back first.
pub fn close<P: CloudProvider>(cloud: Result<Cloud<P>, CloudError>, key: &str) -> Closed {
    let closed = cloud.map(|c| (c.close(key), c.landed(key).unwrap_or_default()));
    let (notes, landed) = closed.unwrap_or_else(|e| (Err(e), false));
    Closed {
        told: told(notes),
        landed,
    }
}

fn told(closed: Result<Vec<String>, CloudError>) -> Option<String> {
    let notes = closed.unwrap_or_else(|e| vec![e.to_string()]);
    (!notes.is_empty()).then(|| format!("{TOLD}{}", notes.join("; ")))
}

const SYNC: &str = "cloud sync: ";

/// The part of a lane's note that names the ref a sync kept its commits in, when `why` says it did.
#[must_use]
pub fn kept_note(why: &CloudError) -> Option<String> {
    matches!(why, CloudError::Kept { .. }).then(|| format!("{SYNC}{why}"))
}

/// `note`, then what is `kept` off the branch, unless `note` names a kept ref itself.
#[must_use]
pub fn with_kept(note: Option<String>, kept: Option<&str>) -> Option<String> {
    let Some(kept) = kept else { return note };
    match note {
        Some(note) if note.contains(&shed_cloud::workspace::kept("")) => Some(note),
        Some(note) => Some(format!("{note}; {kept}")),
        None => Some(kept.to_owned()),
    }
}

/// The two parts [`with_kept`] joined.
#[must_use]
pub fn split_kept(note: Option<&str>) -> (Option<&str>, Option<&str>) {
    let Some(note) = note else {
        return (None, None);
    };
    if note.starts_with(SYNC) {
        return (None, Some(note));
    }
    let at = note.find(&format!("; {SYNC}"));
    match at.and_then(|at| note.split_at_checked(at)) {
        Some((own, kept)) => (Some(own), kept.strip_prefix("; ")),
        None => (Some(note), None),
    }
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
    use super::{kept_note, split_kept, told, vm_key, with_kept};
    use shed_cloud::CloudError;

    #[test]
    fn a_kept_ref_follows_the_lane_s_own_note_and_comes_off_again() {
        let why = || CloudError::Kept {
            reference: "refs/shed-cloud/abc".to_owned(),
            why: "a.txt; b.txt is in the way".to_owned(),
            unsaved: false,
        };
        assert_eq!(kept_note(&CloudError::DirtyWorktree), None);
        let kept = kept_note(&why());
        for own in [None, Some("end_turn"), Some("3pm; or later")] {
            let both = with_kept(own.map(str::to_owned), kept.as_deref());
            assert!(
                both.as_ref()
                    .is_some_and(|n| n.contains("refs/shed-cloud/abc"))
            );
            assert!(
                both.as_ref()
                    .is_some_and(|n| n.starts_with(own.unwrap_or_default()))
            );
            assert_eq!(split_kept(both.as_deref()), (own, kept.as_deref()));
            assert_eq!(split_kept(own), (own, None));
        }
        let last = told(Err(why()));
        assert_eq!(with_kept(last.clone(), kept.as_deref()), last);
        assert_eq!(split_kept(last.as_deref()), (last.as_deref(), None));
    }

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
