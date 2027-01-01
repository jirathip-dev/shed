use std::fs::{self, File, OpenOptions, TryLockError};
use std::io::{ErrorKind, Write as _};
use std::os::unix::fs::{DirBuilderExt as _, OpenOptionsExt as _};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use shed_proto::{CloudBranch, CloudEnded, CloudWorkspace};

use crate::error::CloudError;

const KEEP_GONE_SECS: u64 = 24 * 3600;
pub(crate) const START_SECS: u64 = 20 * 60;

/// Lifecycle state of a cloud VM in the local ledger.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum State {
    Starting,
    Up,
    Doomed,
    Gone,
}

/// What happened to a VM, the only thing that moves its record to another [`State`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Turn {
    NeverAsked,
    Ready,
    Doomed,
    Deleted,
}

impl State {
    /// The state after `turn`: an ended VM stays ended, and a doomed one never runs again.
    #[must_use]
    pub fn after(self, turn: Turn) -> Self {
        match (self, turn) {
            (Self::Starting, Turn::Ready) => Self::Up,
            (Self::Starting | Self::Up, Turn::Doomed) => Self::Doomed,
            (Self::Starting | Self::Doomed, Turn::NeverAsked) | (Self::Doomed, Turn::Deleted) => {
                Self::Gone
            }
            (state, _) => state,
        }
    }

    /// Whether the provider may still have it, so it may cost money.
    #[must_use]
    pub fn held(self) -> bool {
        self != Self::Gone
    }
}

/// What the last copy before a VM's deletion found; what is absent it could not tell.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Outcome {
    /// The VM's last commit.
    pub commit: Option<String>,
    /// Where that commit is, seen from the local branch.
    pub branch: Option<CloudBranch>,
    /// The ref that keeps it off the branch.
    pub kept: Option<String>,
    /// Whether uncommitted changes were lost.
    pub unsaved_lost: Option<bool>,
}

/// Persisted record of a cloud VM (written before provider `create` is called).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Record {
    pub name: String,
    pub key: String,
    pub provider: String,
    #[serde(default)]
    pub workspace: CloudWorkspace,
    pub state: State,
    pub id: Option<String>,
    pub created: u64,
    /// When it was found deleted; its record is kept for a day from then.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ended: Option<u64>,
    #[serde(default)]
    pub base: Option<String>,
    /// The VM's last commit the local repository holds, on the branch or in a kept ref.
    #[serde(default)]
    pub head: Option<String>,
    /// The local branch it was started from, the only one its commits go to; none in a record of an older shed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub branch: Option<String>,
    /// The commit shed last left the local branch at; the branch moved on its own when it is at another.
    #[serde(default)]
    pub local: Option<String>,
    /// The local folder it was started for; in `git` mode the worktree's root, which its commits come back to.
    #[serde(default)]
    pub worktree: Option<PathBuf>,
    /// The seconds its setup script adds to the time it may take to start.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub setup_secs: Option<u64>,
    /// Whether the provider refused to create it, so none can still appear.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub refused: bool,
    /// What it held that did not reach the branch.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
    /// Whether the last copy before its deletion left the branch with all its commits.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub landed: bool,
    /// The commits with its uncommitted changes that the local repository keeps, the newest last.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub unsaved: Vec<String>,
    /// What its last copy found; absent until it is made.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub outcome: Option<Outcome>,
}

fn keeps(state: State, ended: &mut Option<u64>, now: u64) -> bool {
    state != State::Gone || now.saturating_sub(*ended.get_or_insert(now)) < KEEP_GONE_SECS
}

fn lasts(state: State, made: bool, setup_secs: Option<u64>, ttl: u64) -> Option<u64> {
    match state {
        State::Starting if !made => Some(START_SECS),
        State::Starting => Some(
            START_SECS
                .saturating_add(setup_secs.unwrap_or_default())
                .min(ttl),
        ),
        State::Up => Some(ttl),
        State::Doomed => Some(0),
        State::Gone => None,
    }
}

impl Record {
    pub(crate) fn lasts(&self, ttl: u64) -> Option<u64> {
        lasts(self.state, self.id.is_some(), self.setup_secs, ttl)
    }

    /// Whether this record is currently starting or running.
    #[must_use]
    pub fn live(&self) -> bool {
        matches!(self.state, State::Starting | State::Up)
    }

    /// How it ended, as far as its last copy could tell.
    #[must_use]
    pub fn ended(&self) -> CloudEnded {
        let found = self.outcome.clone().unwrap_or_default();
        CloudEnded {
            machine: self.name.clone(),
            deleted: self.state == State::Gone,
            commit: found.commit,
            branch: found.branch,
            kept: found.kept,
            unsaved_lost: found.unsaved_lost,
        }
    }

    pub(crate) fn line(&self) -> String {
        self.own_line().unwrap_or_else(|| "HEAD".to_owned())
    }

    pub(crate) fn own_line(&self) -> Option<String> {
        self.branch.as_ref().map(|b| format!("refs/heads/{b}"))
    }
}

/// On-disk JSON ledger with `flock` mutual exclusion and per-VM process hold locks.
pub struct Ledger {
    dir: PathBuf,
}

impl Ledger {
    /// Opens or creates the ledger folder with mode `0700`.
    pub fn open(dir: &Path) -> Result<Self, CloudError> {
        fs::DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(dir)?;
        Ok(Self {
            dir: dir.to_owned(),
        })
    }

    /// Temporary bundle path for `name`.
    #[must_use]
    pub fn scratch(&self, name: &str) -> PathBuf {
        self.dir.join(format!("{name}.bundle"))
    }

    /// Acquires the exclusive non-blocking process hold lock for `name`; returns `Ok(None)` if held.
    pub fn hold(&self, name: &str) -> Result<Option<File>, CloudError> {
        let file = self.lock_file(&format!("{name}.hold"))?;
        match file.try_lock() {
            Ok(()) => Ok(Some(file)),
            Err(TryLockError::WouldBlock) => Ok(None),
            Err(TryLockError::Error(e)) => Err(e.into()),
        }
    }

    /// Waits for the lock that lets one process at a time copy from or delete the VM `name`.
    pub fn alone(&self, name: &str) -> Result<File, CloudError> {
        let file = self.lock_file(&format!("{name}.sync"))?;
        file.lock()?;
        Ok(file)
    }

    /// Removes the lock files of a confirmed-deleted VM.
    pub fn forget_locks(&self, name: &str) {
        for kind in ["hold", "sync"] {
            drop(fs::remove_file(self.dir.join(format!("{name}.{kind}"))));
        }
    }

    fn lock_file(&self, file: &str) -> std::io::Result<File> {
        OpenOptions::new()
            .create(true)
            .write(true)
            .truncate(false)
            .mode(0o600)
            .open(self.dir.join(file))
    }

    /// Reads the current ledger records.
    pub fn read(&self) -> Result<Vec<Record>, CloudError> {
        match fs::read(self.dir.join("machines.json")) {
            Ok(bytes) => Ok(serde_json::from_slice(&bytes)?),
            Err(e) if e.kind() == ErrorKind::NotFound => Ok(Vec::new()),
            Err(e) => Err(e.into()),
        }
    }

    /// Atomically updates the ledger under an exclusive lock.
    pub fn change<T>(
        &self,
        now: u64,
        edit: impl FnOnce(&mut Vec<Record>) -> Result<T, CloudError>,
    ) -> Result<T, CloudError> {
        let lock = self.lock_file("lock")?;
        lock.lock()?;
        let mut records = self.read()?;
        let answer = edit(&mut records)?;
        records.retain_mut(|r| keeps(r.state, &mut r.ended, now));
        let next = self.dir.join("machines.json.new");
        let mut file = OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(true)
            .mode(0o600)
            .open(&next)?;
        file.write_all(&serde_json::to_vec_pretty(&records)?)?;
        file.sync_all()?;
        fs::rename(&next, self.dir.join("machines.json"))?;
        Ok(answer)
    }

    /// Updates the record named `name` atomically.
    pub fn update(
        &self,
        now: u64,
        name: &str,
        edit: impl FnOnce(&mut Record),
    ) -> Result<Record, CloudError> {
        self.change(now, |records| {
            let record = records
                .iter_mut()
                .find(|r| r.name == name)
                .ok_or_else(|| CloudError::Other(format!("{name} is not in the cloud ledger")))?;
            edit(record);
            Ok(record.clone())
        })
    }
}

#[cfg(kani)]
mod laws {
    use super::{KEEP_GONE_SECS, START_SECS, State, Turn, keeps, lasts};

    fn any_state() -> State {
        match kani::any::<u8>() % 4 {
            0 => State::Starting,
            1 => State::Up,
            2 => State::Doomed,
            _ => State::Gone,
        }
    }

    #[kani::proof]
    fn a_vm_ends_once_and_only_when_the_provider_has_none() {
        let turns = [Turn::NeverAsked, Turn::Ready, Turn::Doomed, Turn::Deleted];
        let was = any_state();
        let turn = turns[kani::any_where(|i: &usize| *i < turns.len())];
        let next = was.after(turn);
        if !was.held() {
            assert_eq!(next, State::Gone);
        }
        if was.held() && !next.held() {
            let never = was != State::Up && turn == Turn::NeverAsked;
            assert!(never || (was == State::Doomed && turn == Turn::Deleted));
        }
        if next == State::Up && was != State::Up {
            assert!(was == State::Starting && turn == Turn::Ready);
        }
        if was == State::Doomed {
            assert!(next == State::Doomed || next == State::Gone);
        }
        assert_eq!(next.after(turn), next.after(turn).after(turn));
    }

    #[kani::proof]
    fn only_a_machine_gone_for_a_day_is_forgotten() {
        let (state, was, now) = (any_state(), kani::any::<Option<u64>>(), kani::any::<u64>());
        let mut ended = was;
        let kept = keeps(state, &mut ended, now);
        if state == State::Gone {
            assert_eq!(ended, Some(was.unwrap_or(now)));
            let since = was.unwrap_or(now);
            assert_eq!(kept, now < since || now - since < KEEP_GONE_SECS);
        } else {
            assert!(kept);
            assert_eq!(ended, was);
        }
        let later = kani::any_where(|t: &u64| *t >= now);
        assert!(kept || !keeps(state, &mut ended, later));
    }

    #[kani::proof]
    fn every_machine_not_gone_has_a_time_limit() {
        let (state, made, setup, ttl) = (any_state(), kani::any(), kani::any(), kani::any());
        let limit = lasts(state, made, setup, ttl);
        assert_eq!(limit.is_none(), state == State::Gone);
        if let Some(limit) = limit {
            assert!(limit <= if made { ttl } else { ttl.max(START_SECS) });
            assert!(state != State::Doomed || limit == 0);
            assert!(state != State::Up || limit == ttl);
        }
    }
}
