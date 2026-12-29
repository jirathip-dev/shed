#![forbid(unsafe_code)]

mod boat;
pub mod bridge;
pub mod error;
pub mod ledger;
pub mod provider;
mod setup;
mod shared;
pub mod workspace;

use std::fmt::Write as _;
use std::fs::{self, File};
use std::path::{Path, PathBuf};
use std::time::Duration;

use shed_proto::{CloudBranch, CloudWorkspace};

pub use bridge::{
    BridgeConfig, acp_authenticate, agent_command, find_program, free_port_script, probe_script,
    render_remote_script, tunnel_ends,
};
pub use error::CloudError;
pub use ledger::{Ledger, Outcome, Record, State};
pub use provider::{CreateOrder, Provider, SpawnSpec, TunnelSpec};
pub use setup::Setup;
use shared::Shared;
use workspace::Look;
pub use workspace::{Since, Tree, prepare_script};

/// Default compute provider name.
pub const DEFAULT_PROVIDER: &str = "boat";

const STEP: Duration = Duration::from_mins(2);
const COPY: Duration = Duration::from_mins(3);
const START_SECS: u64 = 20 * 60;
const GRACE: Duration = Duration::from_mins(15);
const HANDOFF_BYTES: usize = 256 * 1024;
const LABEL: &str = "shed-cloud";
const LAST_LOOKS: usize = 5;

/// Whether `provider` is a supported compute backend name.
#[must_use]
pub fn is_supported_provider(provider: &str) -> bool {
    provider == DEFAULT_PROVIDER
}

/// Instantiates a boxed compute provider by generic name (keeping backend specifics inside its adapter).
pub fn open_provider(
    provider: &str,
    bin: PathBuf,
    api_key: Option<String>,
) -> Result<Box<dyn Provider>, CloudError> {
    match provider {
        DEFAULT_PROVIDER => Ok(Box::new(boat::Boat::new(bin, api_key))),
        other => Err(CloudError::UnknownProvider(other.to_owned())),
    }
}

/// Opens a provider-agnostic `Cloud` coordinator by generic provider name.
pub fn open_cloud(
    dir: &Path,
    provider: &str,
    bin: PathBuf,
    api_key: Option<String>,
    limits: Limits,
    clock: fn() -> u64,
) -> Result<Cloud<Box<dyn Provider>>, CloudError> {
    let backend = open_provider(provider, bin, api_key)?;
    Cloud::open(dir, backend, limits, clock)
}

/// Owner-configured cloud compute guardrails (concurrency and TTL).
#[derive(Clone, Debug)]
pub struct Limits {
    pub size: String,
    pub ttl: Duration,
    pub max_machines: usize,
}

struct Source {
    root: PathBuf,
    inside: String,
    upstream: Option<String>,
    branch: Option<String>,
    base: Option<String>,
    shared: Vec<Shared>,
    setup: Option<setup::Script>,
}

impl Source {
    fn of(
        workspace: CloudWorkspace,
        folder: &Path,
        upstream: Option<&str>,
        (shared_repos, setups): (&[PathBuf], &[Setup]),
    ) -> Result<Self, CloudError> {
        let setup = setup::find(folder, setups)?;
        if workspace == CloudWorkspace::Scratch {
            return Ok(Self {
                root: folder.to_owned(),
                inside: String::new(),
                upstream: None,
                branch: None,
                base: None,
                shared: Vec::new(),
                setup,
            });
        }
        let (root, inside) = workspace::locate(folder)?;
        let tree = Tree(&root);
        let upstream = tree.upstream(upstream)?;
        tree.ensure_clean()?;
        let (branch, base) = tree.start_point()?;
        let shared = shared::find(&tree, shared_repos)?;
        Ok(Self {
            root,
            inside,
            upstream,
            branch: Some(branch),
            base: Some(base),
            shared,
            setup,
        })
    }
}

/// A provisioned cloud VM held alive by the process lock `_hold`.
#[derive(Debug)]
pub struct Machine {
    pub id: String,
    pub name: String,
    pub workspace: CloudWorkspace,
    /// The folder on the VM the agent works in: where the lane's folder is in the local worktree.
    pub workdir: PathBuf,
    hold: File,
}

impl Drop for Machine {
    fn drop(&mut self) {
        self.hold.unlock().ok();
    }
}

/// Result of attempting to start a cloud VM.
#[derive(Debug)]
pub enum Start {
    Ready(Machine),
    Fallback(CloudError),
}

/// Summary of commits and optional handoff files pulled back from a `git` workspace VM.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Brought {
    pub head: String,
    pub commits: usize,
    pub files: Vec<String>,
}

#[derive(Default)]
enum Commits {
    #[default]
    Unknown,
    Landed,
    Away(String),
}

#[derive(Default)]
struct Left {
    commits: Commits,
    head: Option<String>,
    branch: Option<CloudBranch>,
    unsaved: Vec<String>,
    had: bool,
    lost: bool,
    unsynced: bool,
}

impl Left {
    fn told(&self, name: &str, lost: Option<&CloudError>) -> Option<String> {
        let mut parts = Vec::new();
        if let Commits::Away(why) = &self.commits {
            parts.push(why.clone());
        }
        if let Some((latest, earlier)) = self.unsaved.split_last() {
            let whose = match self.commits {
                Commits::Unknown | Commits::Away(_) => "its".to_owned(),
                Commits::Landed => format!("the branch has all commits of {name}, its"),
            };
            let latest = workspace::kept(latest);
            let mut at = format!("{whose} uncommitted changes are kept at {latest}");
            for one in earlier {
                write!(at, ", an earlier version at {}", workspace::kept(one)).ok();
            }
            parts.push(at);
        }
        if let Some(e) = lost {
            parts.push(if !self.unsaved.is_empty() {
                format!("what that ref lacks is lost: {e}")
            } else if self.had {
                format!("{name} had uncommitted changes, which are lost: {e}")
            } else {
                format!("{name} may have had uncommitted changes, which are lost: {e}")
            });
        }
        (!parts.is_empty()).then(|| parts.join("; "))
    }

    fn stays(&self, name: &str, what: &str, why: &CloudError) -> CloudError {
        let told = self.told(name, None).map(|told| format!("; {told}"));
        CloudError::Other(format!(
            "{name} stays up until its TTL, its {what}: {why}{}",
            told.unwrap_or_default()
        ))
    }

    fn unsaved_lost(&self, failed: Option<&CloudError>) -> Option<bool> {
        match failed {
            None => Some(false),
            Some(_) => self.lost.then_some(true),
        }
    }
}

struct Rescued {
    note: Option<String>,
    landed: bool,
    outcome: Outcome,
}

/// Summary of an orphan sweep pass.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Swept {
    pub gone: Vec<String>,
    /// Those of `gone` that were past their TTL.
    pub expired: Vec<String>,
    pub left: Vec<(String, String)>,
    /// What a deleted VM held that did not reach its worktree's branch.
    pub notes: Vec<String>,
}

/// Cloud VM lifecycle coordinator backed by a local JSON ledger and pluggable `Provider`.
pub struct Cloud<P: Provider> {
    provider: P,
    limits: Limits,
    ledger: Ledger,
    clock: fn() -> u64,
    shared_repos: Vec<PathBuf>,
    setups: Vec<Setup>,
    on_setup: Box<dyn Fn(&str) + Send + Sync>,
}

impl<P: Provider> Cloud<P> {
    /// Opens a cloud coordinator storing its ledger in `dir`.
    pub fn open(
        dir: &Path,
        provider: P,
        limits: Limits,
        clock: fn() -> u64,
    ) -> Result<Self, CloudError> {
        Ok(Self {
            provider,
            limits,
            ledger: Ledger::open(dir)?,
            clock,
            shared_repos: Vec::new(),
            setups: Vec::new(),
            on_setup: Box::new(|_| ()),
        })
    }

    /// Lets a `git` VM get copies of those of `repos`, paths of git repositories on this host, that its project's `Cargo.lock` needs.
    #[must_use]
    pub fn sharing(mut self, repos: Vec<PathBuf>) -> Self {
        self.shared_repos = repos;
        self
    }

    /// Runs the script `setups` has for a lane's repository on each new VM, and calls `tell` with the VM's name before that.
    #[must_use]
    pub fn preparing(
        mut self,
        setups: Vec<Setup>,
        tell: impl Fn(&str) + Send + Sync + 'static,
    ) -> Self {
        (self.setups, self.on_setup) = (setups, Box::new(tell));
        self
    }

    /// Reference to the underlying compute provider.
    #[must_use]
    pub fn provider(&self) -> &P {
        &self.provider
    }

    /// Provisions a throwaway VM for `key` in `workspace` mode (`git` or `scratch`).
    pub fn start(
        &self,
        key: &str,
        workspace: CloudWorkspace,
        worktree: &Path,
        upstream: Option<&str>,
        forbid_paths: &[String],
    ) -> Start {
        let owner = (self.shared_repos.as_slice(), self.setups.as_slice());
        let reserved = Source::of(workspace, worktree, upstream, owner).and_then(|source| {
            let (name, hold) = self.reserve(key, workspace, &source)?;
            Ok((source, name, hold))
        });
        let (source, name, hold) = match reserved {
            Ok(reserved) => reserved,
            Err(e) => return Start::Fallback(e),
        };
        let ready = self.build(&name, workspace, &source, forbid_paths, hold);
        drop(fs::remove_file(self.ledger.scratch(&name)));
        match ready {
            Ok(machine) => Start::Ready(machine),
            Err(e) => {
                if let Err(left) = self.doom(&name) {
                    return Start::Fallback(CloudError::Other(format!(
                        "{e}; {name} still needs deletion: {left}"
                    )));
                }
                Start::Fallback(e)
            }
        }
    }

    fn reserve(
        &self,
        key: &str,
        workspace: CloudWorkspace,
        source: &Source,
    ) -> Result<(String, File), CloudError> {
        let plain = |b: u8| b.is_ascii_alphanumeric() || b == b'-';
        if !(1..=60).contains(&key.len()) || !key.bytes().all(plain) {
            return Err(CloudError::InvalidKey(key.to_owned()));
        }
        let now = (self.clock)();
        self.ledger.change(now, |records| {
            if records.iter().any(|r| r.key == key && r.live()) {
                return Err(CloudError::AlreadyActive(key.to_owned()));
            }
            let in_use = records.iter().filter(|r| r.state != State::Gone).count();
            if in_use >= self.limits.max_machines {
                return Err(CloudError::MachineLimit {
                    in_use,
                    limit: self.limits.max_machines,
                });
            }
            let name = format!("{key}-{now}");
            if records.iter().any(|r| r.name == name) {
                return Err(CloudError::Other(format!("{name} was already used")));
            }
            let hold = self.ledger.hold(&name)?.ok_or_else(|| {
                CloudError::Other("another process holds this machine".to_owned())
            })?;
            for old in records.iter_mut().filter(|r| r.key == key) {
                old.note = None;
            }
            records.push(Record {
                name: name.clone(),
                key: key.to_owned(),
                provider: self.provider.name().to_owned(),
                workspace,
                state: State::Starting,
                id: None,
                created: now,
                ended: None,
                base: source.base.clone(),
                head: source.base.clone(),
                branch: source.branch.clone(),
                local: source.base.clone(),
                worktree: Some(source.root.clone()),
                setup_secs: (source.setup.as_ref())
                    .map(|s| s.limit.saturating_add(COPY).saturating_add(STEP).as_secs()),
                refused: false,
                note: None,
                landed: false,
                unsaved: Vec::new(),
                outcome: None,
            });
            Ok((name, hold))
        })
    }

    fn build(
        &self,
        name: &str,
        workspace: CloudWorkspace,
        source: &Source,
        forbid_paths: &[String],
        hold: File,
    ) -> Result<Machine, CloudError> {
        let label_val = label(name);
        let made = self.provider.create(&CreateOrder {
            name,
            label: &label_val,
            size: &self.limits.size,
            ttl: self.limits.ttl.saturating_add(GRACE),
        });
        let id = match made {
            Ok(id) => id,
            Err(e) => {
                self.not_made(name, &e)?;
                return Err(e);
            }
        };
        self.save(name, |r| r.id = Some(id.clone()))?;
        let prep = workspace::prepare_script(self.provider.preflight_checks(), forbid_paths);
        self.provider
            .exec_ok(&id, &prep, STEP, "verifying clean VM")?;
        if let Some(setup) = &source.setup {
            (self.on_setup)(name);
            let scratch = self.ledger.scratch(name);
            setup.run(&self.provider, (&id, &prep), &scratch, (COPY, STEP))?;
        }
        let top = match workspace {
            CloudWorkspace::Git => {
                let from = source.branch.as_deref().zip(source.base.as_deref());
                let from = from
                    .ok_or_else(|| CloudError::Other("missing branch or base commit".to_owned()))?;
                let (tree, upstream) = (Tree(&source.root), source.upstream.as_deref());
                let bundle = self.ledger.scratch(name);
                tree.pack(&bundle, upstream)?;
                self.provider.scp(
                    workspace::path_str(&bundle)?,
                    &format!("{id}:code.bundle"),
                    COPY,
                )?;
                let script = workspace::unpack_script(&tree, from, upstream)?;
                self.provider
                    .exec_ok(&id, &script, STEP, "unpacking git workspace")?;
                self.share(name, &id, &source.shared)?;
                "repo"
            }
            CloudWorkspace::Scratch => "workspace",
        };
        let at = format!("~/{top}/{}", workspace::quote(&source.inside));
        let enter = format!("mkdir -p {at} && cd {at} && pwd -P");
        let workdir = self
            .provider
            .exec_ok(&id, &enter, STEP, "entering the VM's folder")?;
        let record = self.save(name, |r| {
            if r.state == State::Starting {
                r.state = State::Up;
            }
        })?;
        if record.state != State::Up {
            return Err(CloudError::Other(
                "the cloud machine was doomed while starting".to_owned(),
            ));
        }
        Ok(Machine {
            id,
            name: name.to_owned(),
            workspace,
            workdir: workdir.trim_end_matches('\n').into(),
            hold,
        })
    }

    fn share(&self, name: &str, id: &str, shared: &[Shared]) -> Result<(), CloudError> {
        let bundle = self.ledger.scratch(name);
        let folder = bundle.with_extension("repo");
        for (nth, repo) in shared.iter().enumerate() {
            let packed = repo.pack(&folder, &bundle);
            drop(fs::remove_dir_all(&folder));
            packed?;
            let sent = format!("shared-{nth}.bundle");
            let from = workspace::path_str(&bundle)?;
            self.provider.scp(from, &format!("{id}:{sent}"), COPY)?;
            let script = repo.unpack_script(nth, &sent);
            self.provider
                .exec_ok(id, &script, STEP, "unpacking a shared repository")?;
        }
        Ok(())
    }

    fn not_made(&self, name: &str, why: &CloudError) -> Result<(), CloudError> {
        let never_asked = matches!(why, CloudError::NotRun { .. });
        self.save(name, |r| {
            r.refused = why.is_definite();
            if never_asked {
                r.state = State::Gone;
            }
        })?;
        if never_asked {
            self.ledger.forget_locks(name);
        }
        Ok(())
    }

    /// Brings a `git` VM's commits back to the worktree it was started from; those its branch cannot take stay in a local ref the error names.
    pub fn bring_back(&self, key: &str, handoff_files: &[&str]) -> Result<Brought, CloudError> {
        let name = self.up(key)?.0.name;
        let _alone = self.ledger.alone(&name)?;
        let (record, id) = self.up(key)?;
        self.bring(&record, &id, handoff_files)
    }

    fn bring(
        &self,
        record: &Record,
        id: &str,
        handoff_files: &[&str],
    ) -> Result<Brought, CloudError> {
        if record.workspace == CloudWorkspace::Scratch {
            return Ok(Brought {
                head: String::new(),
                commits: 0,
                files: Vec::new(),
            });
        }
        let root = record.worktree.as_deref();
        let root = root.ok_or_else(|| CloudError::Other("record has no worktree".to_owned()))?;
        let brought = self.copy_back(record, id, &Tree(root), handoff_files);
        drop(fs::remove_file(self.ledger.scratch(&record.name)));
        brought.map_err(|e| {
            if e.is_not_found() {
                let since = record.head.as_deref().unwrap_or_default();
                CloudError::Vanished {
                    name: record.name.clone(),
                    since: since.chars().take(12).collect(),
                }
            } else {
                e
            }
        })
    }

    fn copy_back(
        &self,
        record: &Record,
        id: &str,
        tree: &Tree<'_>,
        handoff_files: &[&str],
    ) -> Result<Brought, CloudError> {
        let base = record
            .base
            .as_deref()
            .ok_or_else(|| CloudError::Other("record has no base commit".to_owned()))?;
        let left_at = record.local.as_deref().unwrap_or(base);
        let line = record.line();
        let look = "cd ~/repo && git rev-parse HEAD";
        let said = self.provider.exec_ok(id, look, STEP, "reading VM branch")?;
        let head = said
            .split_whitespace()
            .next()
            .filter(|w| workspace::is_commit(w))
            .ok_or_else(|| CloudError::Other("the VM named no commit".to_owned()))?;
        let holds = |tip: &str, since: Since| match since.new {
            0 => true,
            _ => tip != base && tree.has(tip, head),
        };
        let line_tip = |since: Since| tree.tip(&line).filter(|tip| holds(tip, since));
        let known = tree.commits(base, head).ok();
        let merged = known.is_some_and(|c| c.new == 0 || line_tip(c).is_some());
        let here = merged || (known.is_some() && tree.keeps(head));
        if !here {
            let pack = format!("cd ~/repo && git bundle create -q ~/back.bundle {base}..HEAD");
            self.provider.exec_ok(id, &pack, STEP, "packing commits")?;
            let bundle = self.ledger.scratch(&record.name);
            self.provider.scp(
                &format!("{id}:back.bundle"),
                workspace::path_str(&bundle)?,
                COPY,
            )?;
            tree.keep(&bundle, head)?;
        }
        let commits = known.map_or_else(|| tree.commits(base, head), Ok)?;
        self.save(&record.name, |r| r.head = Some(head.to_owned()))?;
        let alone = tree.alone()?;
        let tip = if merged {
            tree.tip(&line)
        } else if let Some(tip) = line_tip(commits) {
            Some(tip)
        } else {
            tree.forward(record.branch.as_deref(), left_at, head, commits)
                .map_err(|e| CloudError::Kept {
                    reference: workspace::kept(head),
                    why: e.to_string(),
                })?;
            Some(head.to_owned())
        };
        if let Some(tip) = tip {
            if tip == head {
                self.save(&record.name, |r| r.local = Some(head.to_owned()))?;
            }
            tree.drop_merged(&tip)?;
        }
        drop(alone);
        let mut came = Vec::new();
        for file in handoff_files {
            if let Some(text) = self.handoff(id, file)? {
                tree.place(file, &text)?;
                came.push((*file).to_owned());
            }
        }
        Ok(Brought {
            head: head.to_owned(),
            commits: commits.new,
            files: came,
        })
    }

    fn handoff(&self, id: &str, file: &str) -> Result<Option<String>, CloudError> {
        let path = workspace::quote(file);
        let most = HANDOFF_BYTES + 1;
        let script = format!(
            "cd ~/repo && [ -f {path} ] && [ ! -L {path} ] || exit 44; head -c {most} -- {path}"
        );
        match self.provider.exec(id, &script, STEP)? {
            (0, text) if text.len() <= HANDOFF_BYTES => Ok(Some(text)),
            (0, _) => Err(CloudError::Other(format!(
                "{file} on the VM exceeds {HANDOFF_BYTES} bytes"
            ))),
            (44, _) => Ok(None),
            (code, _) => Err(CloudError::CommandFailed {
                command: format!("read {file}"),
                message: format!("exited {code}"),
            }),
        }
    }

    fn up(&self, key: &str) -> Result<(Record, String), CloudError> {
        let record = self
            .ledger
            .read()?
            .into_iter()
            .find(|r| r.key == key && r.state == State::Up)
            .ok_or(CloudError::Lost)?;
        let id = record.id.clone().ok_or(CloudError::Lost)?;
        Ok((record, id))
    }

    /// Marks every non-gone VM for `key` as doomed and deletes it, whatever it holds.
    pub fn discard(&self, key: &str) -> Result<(), CloudError> {
        for name in self.of(key)? {
            self.doom(&name)?;
        }
        Ok(())
    }

    /// Brings back and deletes every VM of `key`, and tells what is not on the branch, also of one a sweep ended; one it could not copy stays up.
    pub fn close(&self, key: &str) -> Result<Vec<String>, CloudError> {
        let mut left = Vec::new();
        for name in self.of(key)? {
            left.extend(self.end(&name, false).err());
        }
        let records = self.ledger.read()?.into_iter();
        let notes = records.filter(|r| r.key == key).filter_map(|r| r.note);
        if left.is_empty() {
            return Ok(notes.collect());
        }
        let told: Vec<_> = notes.chain(left.iter().map(ToString::to_string)).collect();
        Err(CloudError::Other(told.join("; ")))
    }

    /// Whether the branch got all the commits of `key`'s latest VM when it was closed; `false` until then.
    pub fn landed(&self, key: &str) -> Result<bool, CloudError> {
        let records = self.ledger.read()?;
        let latest = records.iter().rfind(|r| r.key == key);
        Ok(latest.is_some_and(|r| r.landed))
    }

    fn of(&self, key: &str) -> Result<Vec<String>, CloudError> {
        let records = self.ledger.read()?.into_iter();
        let left = records.filter(|r| r.key == key && r.state != State::Gone);
        Ok(left.map(|r| r.name).collect())
    }

    fn end(&self, name: &str, last: bool) -> Result<Option<String>, CloudError> {
        let _alone = self.ledger.alone(name)?;
        let records = self.ledger.read()?;
        let Some(record) = records.into_iter().find(|r| r.name == name) else {
            return Ok(None);
        };
        let Some(rescued) = self.rescue(&record, last)? else {
            return self.doom(name).map(|()| record.note);
        };
        let note = rescued.note.or(record.note);
        self.save(name, |r| {
            r.note.clone_from(&note);
            (r.landed, r.outcome) = (rescued.landed, Some(rescued.outcome));
        })?;
        self.doom(name).map(|()| note)
    }

    fn rescue(&self, record: &Record, last: bool) -> Result<Option<Rescued>, CloudError> {
        let (State::Up, Some(id)) = (record.state, &record.id) else {
            return Ok(None);
        };
        let unknown = |note, landed| Rescued {
            note,
            landed,
            outcome: Outcome::default(),
        };
        if record.workspace == CloudWorkspace::Scratch {
            return Ok(Some(unknown(None, true)));
        }
        let name = &record.name;
        let mut left = Left {
            unsaved: Self::still_kept(record),
            ..Left::default()
        };
        self.freeze(id).ok();
        match self.sync_last(record, id, &mut left) {
            Ok(()) => {}
            Err(e @ CloudError::Vanished { .. }) => {
                left.commits = Commits::Away(e.to_string());
                return Ok(Some(unknown(left.told(name, None), false)));
            }
            Err(e) if last => {
                let why = format!("the last commits of {name} did not come back: {e}");
                left.commits = Commits::Away(why);
                left.unsynced = true;
            }
            Err(e) => return Err(left.stays(name, "commits could not be copied", &e)),
        }
        let failed = self.keep_unsaved(record, id, &mut left, last).err();
        let landed = matches!(left.commits, Commits::Landed);
        match failed {
            Some(e) if !last && !e.is_not_found() => {
                self.save(name, |r| r.landed = landed)?;
                Err(left.stays(name, "uncommitted changes could not be kept", &e))
            }
            failed => Ok(Some(Rescued {
                note: left.told(name, failed.as_ref()),
                landed,
                outcome: Self::outcome(record, &left, failed.as_ref()),
            })),
        }
    }

    fn outcome(record: &Record, left: &Left, failed: Option<&CloudError>) -> Outcome {
        let mut found = Outcome {
            commit: left.head.clone(),
            unsaved_lost: left.unsaved_lost(failed),
            ..Outcome::default()
        };
        let (Some(root), Some(commit)) = (&record.worktree, &left.head) else {
            return found;
        };
        let tree = Tree(root);
        found.branch = if failed.is_none() {
            left.branch
        } else {
            let line = record.own_line();
            line.and_then(|line| tree.stands(&line, commit))
        };
        let kept = found.branch != Some(CloudBranch::At) && tree.keeps(commit);
        found.kept = kept.then(|| workspace::kept(commit));
        found
    }

    fn still_kept(record: &Record) -> Vec<String> {
        let Some(root) = &record.worktree else {
            return Vec::new();
        };
        let kept = record.unsaved.iter().filter(|c| Tree(root).keeps(c));
        kept.cloned().collect()
    }

    fn freeze(&self, id: &str) -> Result<(), CloudError> {
        let script = workspace::freeze_script();
        self.provider
            .exec_ok(id, &script, STEP, "freezing the agent")
            .map(drop)
    }

    fn sync_last(&self, record: &Record, id: &str, left: &mut Left) -> Result<(), CloudError> {
        let (head, commits) = match self.bring(record, id, &[]) {
            Ok(brought) => (brought.head, Commits::Landed),
            Err(e) => {
                let CloudError::Kept { reference, .. } = &e else {
                    return Err(e);
                };
                let head = reference.replace(&workspace::kept(""), "");
                (head, Commits::Away(e.to_string()))
            }
        };
        (left.head, left.commits) = (Some(head), commits);
        Ok(())
    }

    fn keep_unsaved(
        &self,
        record: &Record,
        id: &str,
        left: &mut Left,
        last: bool,
    ) -> Result<(), CloudError> {
        let (Some(root), Some(base)) = (&record.worktree, &record.base) else {
            return Err(CloudError::Other(
                "record has no worktree or base commit".to_owned(),
            ));
        };
        let tree = Tree(root);
        for _ in 0..LAST_LOOKS {
            let look = self.look_unsaved(record, id, base, &left.unsaved)?;
            left.head = Some(look.head.clone());
            let mut settled = true;
            if let Some(commit) = look.unsaved {
                left.had = true;
                if !tree.keeps(&commit) {
                    settled = false;
                    self.copy_unsaved(record, id, &tree, &commit)
                        .inspect_err(|_| left.lost = tree.lost(&commit))?;
                }
                left.unsaved.retain(|c| *c != commit);
                left.unsaved.push(commit);
                self.save(&record.name, |r| r.unsaved.clone_from(&left.unsaved))?;
            }
            let head = &look.head;
            let stands = if settled || head != base {
                tree.stands(&record.line(), head)
            } else {
                None
            };
            left.branch = stands.filter(|_| record.branch.is_some());
            let landed =
                head == base || matches!(stands, Some(CloudBranch::At | CloudBranch::Past));
            let here = || landed || tree.keeps(head) || tree.has(base, head);
            if left.unsynced || !here() {
                settled = false;
                if !left.unsynced {
                    left.commits = Commits::Away(format!("commit {head} did not come back"));
                }
                self.sync_last(&self.up(&record.key)?.0, id, left)?;
                left.unsynced = false;
            }
            if settled || (look.missed.is_some() && !last) {
                return look
                    .missed
                    .map_or(Ok(()), |why| Err(CloudError::Other(why)));
            }
        }
        Err(CloudError::Other("the VM's files keep changing".to_owned()))
    }

    fn look_unsaved(
        &self,
        record: &Record,
        id: &str,
        base: &str,
        kept: &[String],
    ) -> Result<Look, CloudError> {
        let message = format!("Uncommitted changes of cloud machine {}", record.name);
        let script = workspace::unsaved_script(base, &message, kept);
        let what = "committing uncommitted changes";
        let said = self.provider.exec_ok(id, &script, STEP, what)?;
        Look::read(&said).ok_or_else(|| CloudError::Other("the VM named no commit".to_owned()))
    }

    fn copy_unsaved(
        &self,
        record: &Record,
        id: &str,
        tree: &Tree<'_>,
        commit: &str,
    ) -> Result<(), CloudError> {
        let bundle = self.ledger.scratch(&record.name);
        let to = workspace::path_str(&bundle)?;
        let copied = self
            .provider
            .scp(&format!("{id}:back.bundle"), to, COPY)
            .and_then(|()| tree.keep_unsaved(&bundle, commit));
        drop(fs::remove_file(&bundle));
        copied
    }

    /// Reacquires the process hold lock for an existing VM ledger `name`.
    pub fn acquire_hold(&self, name: &str) -> Result<Option<File>, CloudError> {
        self.ledger.hold(name)
    }

    /// Ends the VMs with a free process lock and a key not `live`, and those past their TTL, commits brought back first.
    pub fn sweep(&self, live: impl Fn(&str) -> bool) -> Result<Swept, CloudError> {
        let now = (self.clock)();
        let mut swept = Swept::default();
        for record in self.ledger.read()? {
            let age = now.saturating_sub(record.created);
            let limit = match record.state {
                State::Starting if record.id.is_none() => START_SECS,
                State::Starting => START_SECS
                    .saturating_add(record.setup_secs.unwrap_or_default())
                    .min(self.limits.ttl.as_secs()),
                State::Up => self.limits.ttl.as_secs(),
                State::Doomed => 0,
                State::Gone => continue,
            };
            let last = age >= limit;
            let hold = if last || live(&record.key) {
                None
            } else {
                self.ledger.hold(&record.name)?
            };
            if !last && hold.is_none() {
                continue;
            }
            match self.end(&record.name, last) {
                Ok(note) => {
                    if age >= self.limits.ttl.as_secs() {
                        swept.expired.push(record.name.clone());
                    }
                    swept.gone.push(record.name);
                    swept.notes.extend(note);
                }
                Err(e) => swept.left.push((record.name, e.to_string())),
            }
        }
        Ok(swept)
    }

    fn doom(&self, name: &str) -> Result<(), CloudError> {
        let record = self.save(name, |r| {
            if r.live() {
                r.state = State::Doomed;
            }
        })?;
        self.settle(&record)
    }

    fn settle(&self, record: &Record) -> Result<(), CloudError> {
        if record.state == State::Gone {
            return Ok(());
        }
        let ids = match &record.id {
            Some(id) => vec![id.clone()],
            None => self.provider.list_labelled(&label(&record.name))?,
        };
        let age = (self.clock)().saturating_sub(record.created);
        if ids.is_empty() && !record.refused && age < START_SECS {
            return Err(CloudError::Other(format!(
                "{} may still be creating {}",
                self.provider.name(),
                record.name
            )));
        }
        for id in &ids {
            self.provider.delete(id)?;
            if self.provider.exists(id)? {
                return Err(CloudError::Other(format!(
                    "{} still lists {id} after deletion",
                    self.provider.name()
                )));
            }
        }
        self.save(&record.name, |r| r.state = State::Gone)?;
        self.ledger.forget_locks(&record.name);
        Ok(())
    }

    fn save(&self, name: &str, edit: impl FnOnce(&mut Record)) -> Result<Record, CloudError> {
        self.ledger.update((self.clock)(), name, edit)
    }
}

fn label(name: &str) -> String {
    format!("{LABEL}={name}")
}
