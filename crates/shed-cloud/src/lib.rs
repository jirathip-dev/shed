#![forbid(unsafe_code)]

mod boat;
pub mod bridge;
pub mod error;
pub mod ledger;
pub mod provider;
mod shared;
pub mod workspace;

use std::fs::{self, File};
use std::path::{Path, PathBuf};
use std::time::Duration;

use shed_proto::CloudWorkspace;

pub use bridge::{
    BridgeConfig, acp_authenticate, agent_command, find_program, probe_script, render_remote_script,
};
pub use error::CloudError;
pub use ledger::{Ledger, Record, State};
pub use provider::{CreateOrder, Provider, SpawnSpec, TunnelSpec};
use shared::Shared;
pub use workspace::{Tree, prepare_script};

/// Default compute provider name.
pub const DEFAULT_PROVIDER: &str = "boat";

const STEP: Duration = Duration::from_mins(2);
const COPY: Duration = Duration::from_mins(3);
const START_SECS: u64 = 20 * 60;
const GRACE: Duration = Duration::from_mins(15);
const HANDOFF_BYTES: usize = 256 * 1024;
const LABEL: &str = "shed-cloud";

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
    base: Option<String>,
    shared: Vec<Shared>,
}

impl Source {
    fn of(
        workspace: CloudWorkspace,
        folder: &Path,
        upstream: Option<&str>,
        shared_repos: &[PathBuf],
    ) -> Result<Self, CloudError> {
        if workspace == CloudWorkspace::Scratch {
            return Ok(Self {
                root: folder.to_owned(),
                inside: String::new(),
                upstream: None,
                base: None,
                shared: Vec::new(),
            });
        }
        let (root, inside) = workspace::locate(folder)?;
        let tree = Tree(&root);
        let upstream = tree.upstream(upstream)?;
        tree.ensure_clean()?;
        let base = Some(tree.head()?);
        let shared = shared::find(&tree, shared_repos)?;
        Ok(Self {
            root,
            inside,
            upstream,
            base,
            shared,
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
    pub unsaved: bool,
    pub files: Vec<String>,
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
        })
    }

    /// Lets a `git` VM get copies of those of `repos`, paths of git repositories on this host, that its project's `Cargo.lock` needs.
    #[must_use]
    pub fn sharing(mut self, repos: Vec<PathBuf>) -> Self {
        self.shared_repos = repos;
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
        let reserved =
            Source::of(workspace, worktree, upstream, &self.shared_repos).and_then(|source| {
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
                base: source.base.clone(),
                head: source.base.clone(),
                local: source.base.clone(),
                worktree: Some(source.root.clone()),
                refused: false,
                note: None,
                landed: false,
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
        let top = match workspace {
            CloudWorkspace::Git => {
                let base = source.base.as_deref();
                let base =
                    base.ok_or_else(|| CloudError::Other("missing base commit".to_owned()))?;
                let (tree, upstream) = (Tree(&source.root), source.upstream.as_deref());
                let bundle = self.ledger.scratch(name);
                tree.pack(&bundle, upstream)?;
                self.provider.scp(
                    workspace::path_str(&bundle)?,
                    &format!("{id}:code.bundle"),
                    COPY,
                )?;
                let script = workspace::unpack_script(&tree, base, upstream)?;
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
                unsaved: false,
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
        let look = "cd ~/repo && git rev-parse HEAD && GIT_OPTIONAL_LOCKS=0 git status --porcelain | wc -l";
        let said = self.provider.exec_ok(id, look, STEP, "reading VM branch")?;
        let mut words = said.split_whitespace();
        let head = words
            .next()
            .filter(|w| workspace::is_commit(w))
            .ok_or_else(|| CloudError::Other("the VM named no commit".to_owned()))?;
        let unsaved = words.next() != Some("0");
        let merged = tree.has(head);
        if !merged && !tree.keeps(head) {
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
        self.save(&record.name, |r| r.head = Some(head.to_owned()))?;
        let alone = tree.alone()?;
        if !merged && !tree.has(head) {
            tree.forward(left_at, base, head)
                .map_err(|e| CloudError::Kept {
                    reference: workspace::kept(head),
                    why: e.to_string(),
                    unsaved,
                })?;
        }
        if tree.head()? == head {
            self.save(&record.name, |r| r.local = Some(head.to_owned()))?;
        }
        tree.drop_merged()?;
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
            commits: tree.commits(base)?,
            unsaved,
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
        let (note, landed) = match self.rescue(&record) {
            Ok(rescued) => rescued,
            Err(e) if last => {
                let why = format!("{name} reached its TTL and its work is lost: {e}");
                (Some(why), false)
            }
            Err(e) => {
                return Err(CloudError::Other(format!(
                    "{name} stays up until its TTL, its commits could not be copied: {e}"
                )));
            }
        };
        if note.is_some() || landed != record.landed {
            self.save(name, |r| {
                r.note = note.clone().or(r.note.take());
                r.landed = landed;
            })?;
        }
        self.doom(name).map(|()| note.or(record.note))
    }

    fn rescue(&self, record: &Record) -> Result<(Option<String>, bool), CloudError> {
        let (State::Up, Some(id)) = (record.state, &record.id) else {
            return Ok((None, record.landed));
        };
        match self.bring(record, id, &[]) {
            Ok(b) => {
                let lost = || format!("{} had uncommitted changes, which are lost", record.name);
                Ok((b.unsaved.then(lost), true))
            }
            Err(e @ CloudError::Kept { unsaved: true, .. }) => {
                let lost = format!("{e}; its uncommitted changes are lost");
                Ok((Some(lost), false))
            }
            Err(e @ (CloudError::Kept { .. } | CloudError::Vanished { .. })) => {
                Ok((Some(e.to_string()), false))
            }
            Err(e) => Err(e),
        }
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
                State::Starting => START_SECS,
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
