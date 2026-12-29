use std::collections::BTreeSet;
use std::ffi::{OsStr, OsString};
use std::fmt::Write as _;
use std::fs::{self, File};
use std::io::{self, BufRead, ErrorKind, Write};
use std::os::unix::ffi::{OsStrExt as _, OsStringExt as _};
use std::os::unix::fs::symlink;
use std::path::{Component, Path, PathBuf};
use std::time::Duration;

use shed_core::runner::sync::{run_timeout, talk_timeout};
use shed_proto::CloudBranch;

use crate::error::CloudError;

const GIT_LIMIT: Duration = Duration::from_mins(2);
const GIT_VARS: [(&str, &str); 1] = [("GIT_TERMINAL_PROMPT", "0")];
const GIT_SETTINGS: [&str; 4] = [
    "-c",
    "core.hooksPath=/dev/null",
    "-c",
    "fetch.fsckObjects=true",
];

const ASIDE: &str = "shed-sync";
const ASIDE_LINKS: [&str; 3] = ["config.worktree", "info", "modules"];
const ASIDE_VARS: [(&str, &str); 6] = [
    ("GIT_WORK_TREE", "."),
    ("GIT_CONFIG_COUNT", "2"),
    ("GIT_CONFIG_KEY_0", "core.fsmonitor"),
    ("GIT_CONFIG_VALUE_0", "false"),
    ("GIT_CONFIG_KEY_1", "core.splitIndex"),
    ("GIT_CONFIG_VALUE_1", "false"),
];

const PICKS: [&str; 2] = ["CHERRY_PICK_HEAD", "REVERT_HEAD"];

const KEPT: &str = "refs/shed-cloud/";
const UNSAVED: &str = "refs/shed-cloud/unsaved";

pub(crate) const VM_MARK: &str = "SHED_VM";

/// The ref that keeps `head` in the local repository until the branch holds it.
#[must_use]
pub fn kept(head: &str) -> String {
    format!("{KEPT}{head}")
}

fn failed(args: &[&str], message: impl Into<String>) -> CloudError {
    CloudError::CommandFailed {
        command: format!("git {}", args.first().copied().unwrap_or_default()),
        message: message.into(),
    }
}

fn names(said: &[u8]) -> impl Iterator<Item = PathBuf> {
    let names = said.split(|b| *b == 0).filter(|name| !name.is_empty());
    names.map(|name| OsString::from_vec(name.to_vec()).into())
}

fn moved() -> CloudError {
    CloudError::Other("the local worktree moved independently".to_owned())
}

fn unconcluded() -> CloudError {
    let why = "a merge, cherry-pick or revert is not concluded in the local worktree";
    CloudError::Other(why.to_owned())
}

/// The root of the git worktree that holds the folder `at`, and `at`'s path inside it (empty at the root).
pub fn locate(at: &Path) -> Result<(PathBuf, String), CloudError> {
    let ask = |what: &[&str]| {
        let mut said = Tree(at).raw(&[&["rev-parse"], what].concat())?;
        said.pop_if(|b| *b == b'\n');
        Ok::<_, CloudError>(said)
    };
    let both = ask(&["--show-toplevel", "--show-prefix"])?;
    let mut lines = both.split(|b| *b == b'\n').map(<[u8]>::to_vec);
    let (root, inside) = match (lines.next(), lines.next(), lines.next()) {
        (Some(root), Some(inside), None) => (root, inside),
        _ => (ask(&["--show-toplevel"])?, ask(&["--show-prefix"])?),
    };
    let [root, inside] = [root, inside].map(|path| PathBuf::from(OsString::from_vec(path)));
    Ok((root, path_str(&inside)?.to_owned()))
}

/// How a commit differs from an earlier one.
#[derive(Clone, Copy, Debug, Default)]
pub struct Since {
    /// How many commits it has that the earlier one does not hold.
    pub new: usize,
    /// How many commits of the earlier one it does not hold; it fast-forwards when there are none.
    pub dropped: usize,
}

struct Index {
    at: PathBuf,
    lock: PathBuf,
    env: String,
    held: bool,
}

impl Index {
    fn hold(tree: &Tree<'_>) -> Result<Self, CloudError> {
        let name = tree.exact(&["rev-parse", "--git-path", "index"])?;
        let env = format!("{name}.lock");
        let (at, lock) = (tree.0.join(name), tree.0.join(&env));
        let mut copy = File::create_new(&lock).map_err(|e| {
            if e.kind() != ErrorKind::AlreadyExists {
                return e.into();
            }
            let lock = lock.display();
            CloudError::Other(format!(
                "another git command is changing the local worktree, or left {lock} behind"
            ))
        })?;
        let index = Self {
            at,
            lock,
            env,
            held: true,
        };
        let mut now = File::open(&index.at)?;
        io::copy(&mut now, &mut copy)?;
        copy.set_modified(now.metadata()?.modified()?)?;
        Ok(index)
    }

    fn has_beside(&self, name: &str) -> bool {
        fs::symlink_metadata(self.at.with_file_name(name)).is_ok()
    }

    fn vars(&self) -> Vec<(&str, &str)> {
        let mut vars = GIT_VARS.to_vec();
        vars.push(("GIT_INDEX_FILE", &self.env));
        vars
    }

    fn put(mut self) -> Result<(), CloudError> {
        fs::rename(&self.lock, &self.at)?;
        self.held = false;
        Ok(())
    }
}

impl Drop for Index {
    fn drop(&mut self) {
        if self.held {
            fs::remove_file(&self.lock).ok();
        }
    }
}

struct Aside(PathBuf);

impl Aside {
    fn make(index: &Index, tree: &Tree<'_>, from: &str) -> Result<Self, CloudError> {
        let own = fs::canonicalize(index.at.with_file_name(""))?;
        let common = match fs::read(own.join("commondir")) {
            Ok(said) => own.join(OsStr::from_bytes(said.trim_ascii_end())),
            Err(e) if e.kind() == ErrorKind::NotFound => own.clone(),
            Err(e) => return Err(e.into()),
        };
        let at = own.join(ASIDE);
        match fs::remove_dir_all(&at) {
            Err(e) if e.kind() != ErrorKind::NotFound => return Err(e.into()),
            _ => {}
        }
        fs::create_dir(&at)?;
        let aside = Self(at);
        fs::write(aside.0.join("commondir"), common.as_os_str().as_bytes())?;
        let in_table = common.join("reftable").is_dir();
        if in_table {
            fs::write(aside.0.join("HEAD"), "ref: refs/heads/.invalid\n")?;
            fs::create_dir(aside.0.join("reftable"))?;
            fs::write(aside.0.join("reftable/tables.list"), "")?;
        } else {
            fs::write(aside.0.join("HEAD"), format!("{from}\n"))?;
        }
        for entry in fs::read_dir(&own)? {
            let entry = entry?;
            let name = entry.file_name();
            let shared = name.as_bytes().starts_with(b"sharedindex.");
            if shared || ASIDE_LINKS.iter().any(|link| name == *link) {
                symlink(entry.path(), aside.0.join(&name))?;
            }
        }
        if in_table {
            let set = ["update-ref", "--no-deref", "HEAD", from];
            tree.raw_with(&aside.vars(index)?, &set)?;
        }
        Ok(aside)
    }

    fn vars<'a>(&'a self, index: &'a Index) -> Result<Vec<(&'a str, &'a str)>, CloudError> {
        let mut vars = index.vars();
        vars.push(("GIT_DIR", path_str(&self.0)?));
        vars.extend(ASIDE_VARS);
        Ok(vars)
    }
}

impl Drop for Aside {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).ok();
    }
}

/// Local git worktree helper for `git` workspace mode (hooks disabled, fsck enabled); its path is the worktree's root, as [`locate`] gives it.
pub struct Tree<'a>(pub &'a Path);

impl Tree<'_> {
    pub(crate) fn git(&self, args: &[&str]) -> Result<String, CloudError> {
        let said = self.raw(args)?;
        Ok(String::from_utf8_lossy(&said).trim().to_owned())
    }

    fn exact(&self, args: &[&str]) -> Result<String, CloudError> {
        let mut said = self.raw(args)?;
        said.pop_if(|b| *b == b'\n');
        String::from_utf8(said)
            .map_err(|_| CloudError::Other("a ref's name is not valid UTF-8".to_owned()))
    }

    pub(crate) fn paths(&self, args: &[&str]) -> Result<BTreeSet<PathBuf>, CloudError> {
        Ok(names(&self.raw(args)?).collect())
    }

    pub(crate) fn raw(&self, args: &[&str]) -> Result<Vec<u8>, CloudError> {
        self.raw_with(&GIT_VARS, args)
    }

    fn raw_with(&self, vars: &[(&str, &str)], args: &[&str]) -> Result<Vec<u8>, CloudError> {
        let full = GIT_SETTINGS.iter().chain(args);
        let out = run_timeout("git", full, Some(self.0), vars, GIT_LIMIT);
        let out = out.map_err(|e| failed(args, e.to_string()))?;
        if !out.status.success() {
            return Err(failed(args, String::from_utf8_lossy(&out.stderr).trim()));
        }
        Ok(out.stdout)
    }

    fn asks(&self, args: &[&str]) -> Result<bool, CloudError> {
        let full = GIT_SETTINGS.iter().chain(args);
        let out = run_timeout("git", full, Some(self.0), &GIT_VARS, GIT_LIMIT);
        let out = out.map_err(|e| failed(args, e.to_string()))?;
        match out.status.code() {
            Some(0) => Ok(true),
            Some(1) => Ok(false),
            _ => Err(failed(args, String::from_utf8_lossy(&out.stderr).trim())),
        }
    }

    pub fn branch(&self) -> Result<String, CloudError> {
        self.start_point().map(|(branch, _)| branch)
    }

    pub(crate) fn start_point(&self) -> Result<(String, String), CloudError> {
        let (head, branch) = self.checked_out()?;
        let detached = "the worktree is on a detached HEAD, not a branch";
        let branch = branch.ok_or_else(|| CloudError::Other(detached.to_owned()))?;
        Ok((branch, head))
    }

    pub fn author(&self) -> Result<(String, String), CloudError> {
        let said = self.git(&["config", "-z", "--get-regexp", r"^user\.(name|email)$"])?;
        let last = |key: &str| {
            let entries = said.rsplit('\0');
            let mut set = entries.map(|entry| entry.split_once('\n').unwrap_or((entry, "")));
            let found = set.find(|(name, _)| *name == key);
            found.map_or_else(String::new, |(_, value)| value.trim().to_owned())
        };
        let (name, email) = (last("user.name"), last("user.email"));
        if name.is_empty() || email.is_empty() {
            return Err(CloudError::Other(
                "git user.name and user.email must be set".to_owned(),
            ));
        }
        Ok((name, email))
    }

    pub fn ensure_clean(&self) -> Result<(), CloudError> {
        let changed = self.raw(&["status", "--porcelain", "--untracked-files=no"])?;
        if !changed.is_empty() {
            return Err(CloudError::DirtyWorktree);
        }
        Ok(())
    }

    fn ensure_clean_at(&self, index: &Index, branch: &str, at: &str) -> Result<(), CloudError> {
        let ask = [
            "status",
            "--porcelain=v2",
            "--branch",
            "--no-ahead-behind",
            "--untracked-files=no",
        ];
        let said = self.raw_with(&index.vars(), &ask)?;
        let (about, changed): (Vec<_>, Vec<_>) = said
            .split(|b| *b == b'\n')
            .filter(|line| !line.is_empty())
            .partition(|line| line.starts_with(b"# "));
        let told = |what: &str| about.contains(&what.as_bytes());
        if !told(&format!("# branch.oid {at}")) || !told(&format!("# branch.head {branch}")) {
            return Err(moved());
        }
        if !changed.is_empty() {
            return Err(CloudError::DirtyWorktree);
        }
        Ok(())
    }

    /// The full name of the ref `asked` for, unless it is what `HEAD` brings already.
    pub fn upstream(&self, asked: Option<&str>) -> Result<Option<String>, CloudError> {
        let Some(asked) = asked.filter(|u| !u.is_empty() && *u != "HEAD") else {
            return Ok(None);
        };
        let full = ["rev-parse", "--verify", "-q", "--symbolic-full-name", asked];
        let full = if asked.starts_with('-') {
            String::new()
        } else {
            self.exact(&full).unwrap_or_default()
        };
        if !full.starts_with("refs/") {
            let why = format!("upstream {asked} is no branch, tag or other ref of the worktree");
            return Err(CloudError::Other(why));
        }
        let own = format!("refs/heads/{}", self.branch()?);
        Ok(Some(full).filter(|f| *f != own))
    }

    pub fn pack(&self, to: &Path, upstream: Option<&str>) -> Result<(), CloudError> {
        let mut args = vec!["bundle", "create", "-q", path_str(to)?, "HEAD"];
        args.extend(upstream);
        self.git(&args).map(drop)
    }

    pub(crate) fn has(&self, tip: &str, commit: &str) -> bool {
        tip == commit || self.follows(commit, tip)
    }

    pub(crate) fn tip(&self, name: &str) -> Option<String> {
        self.git(&["show-ref", "--verify", "--hash", name]).ok()
    }

    pub(crate) fn stands(&self, name: &str, commit: &str) -> Option<CloudBranch> {
        let tip = self.tip(name)?;
        if tip == commit {
            return Some(CloudBranch::At);
        }
        let whole = || self.cut_short(&tip).is_ok_and(|cut| !cut);
        let lacks = match self.descends(commit, &tip) {
            Ok(true) => return Some(CloudBranch::Past),
            Ok(false) => self.follows(&tip, commit) || whole(),
            Err(_) => self.never_had(&tip, commit) && whole(),
        };
        lacks.then_some(CloudBranch::Lacks)
    }

    fn cut_short(&self, tip: &str) -> Result<bool, CloudError> {
        let list = self.exact(&["rev-parse", "--git-path", "shallow"])?;
        let ends = match fs::read_to_string(self.0.join(list)) {
            Err(e) if e.kind() == ErrorKind::NotFound => return Ok(false),
            ends => ends?,
        };
        let first = self.git(&["rev-list", "--max-parents=0", tip])?;
        Ok(first.lines().any(|c| ends.lines().any(|end| end == c)))
    }

    fn never_had(&self, tip: &str, commit: &str) -> bool {
        let whole = ["-c", "core.commitGraph=false", "rev-list", "--count", tip];
        matches!(self.asks(&["cat-file", "-e", commit]), Ok(false)) && self.raw(&whole).is_ok()
    }

    /// Fetches the bundle's `head` into the ref that keeps it, whatever state the worktree is in.
    pub fn keep(&self, from: &Path, head: &str) -> Result<(), CloudError> {
        self.keep_from(from, "HEAD", head)
    }

    pub(crate) fn keep_unsaved(&self, from: &Path, commit: &str) -> Result<(), CloudError> {
        self.keep_from(from, UNSAVED, commit)
    }

    fn keep_from(&self, from: &Path, name: &str, head: &str) -> Result<(), CloudError> {
        let spec = format!("+{name}:{}", kept(head));
        self.git(&[
            "fetch",
            "-q",
            "--no-tags",
            "--no-write-fetch-head",
            path_str(from)?,
            &spec,
        ])?;
        if !self.keeps(head) {
            return Err(CloudError::Other(
                "copied commits do not match the VM's".to_owned(),
            ));
        }
        Ok(())
    }

    /// Whether `head` is kept already.
    #[must_use]
    pub fn keeps(&self, head: &str) -> bool {
        self.tip(&kept(head)).is_some_and(|at| at == head)
    }

    pub(crate) fn lost(&self, head: &str) -> bool {
        let found = self.raw(&["for-each-ref", &kept(head)]);
        found.is_ok_and(|refs| refs.is_empty())
    }

    /// Waits for the lock that lets one sync at a time move the worktree's branch.
    pub fn alone(&self) -> Result<File, CloudError> {
        let root = File::open(self.0)?;
        root.lock()?;
        Ok(root)
    }

    /// Moves a clean `branch` that is checked out and still at `at`, and no other, to the kept `head`, which must fast-forward from the sent commit by its [`Tree::commits`]; without a `branch`, the one checked out now.
    pub fn forward(
        &self,
        branch: Option<&str>,
        at: &str,
        head: &str,
        since: Since,
    ) -> Result<(), CloudError> {
        let branch = &branch.map_or_else(|| self.branch(), |b| Ok(b.to_owned()))?;
        let or_moved = |e| self.ensure_at(branch, at).err().unwrap_or(e);
        let index = Index::hold(self).map_err(or_moved)?;
        self.ensure_clean_at(&index, branch, at).map_err(or_moved)?;
        if index.has_beside("MERGE_HEAD") || PICKS.iter().any(|name| index.has_beside(name)) {
            return Err(unconcluded());
        }
        if since.dropped > 0 {
            let why = "VM branch does not fast-forward from the sent commit";
            return Err(CloudError::Other(why.to_owned()));
        }
        self.turn(&index, at, head).map_err(or_moved)?;
        let landed = self.advance(branch, at, head).map_err(or_moved);
        if landed.is_ok() && self.ensure_at(branch, head).is_ok() {
            return index.put();
        }
        let now = self.checked_out().map(|(now, _)| now);
        let Err(e) = now.and_then(|now| self.turn(&index, head, &now)) else {
            index.put()?;
            return landed;
        };
        let so_far = landed.err().map_or_else(
            || format!("branch `{branch}` has them now, but it is no longer checked out"),
            |e| e.to_string(),
        );
        let files = if self.turn(&index, head, at).is_ok() {
            index.put()?;
            "the worktree's files are as before the sync, because those of `HEAD` could not be written"
        } else {
            "their files could not be taken out of the worktree again"
        };
        Err(CloudError::Other(format!("{so_far}; {files}: {e}")))
    }

    fn advance(&self, branch: &str, at: &str, head: &str) -> Result<(), CloudError> {
        let args = ["update-ref", "-m", "shed: sync", "--stdin"];
        let full = GIT_SETTINGS.iter().chain(&args);
        let move_it = |to: &mut dyn Write, from: &mut dyn BufRead| {
            let no_pick = PICKS.map(|name| format!("verify {name}\n")).concat();
            write!(to, "start\nupdate HEAD {head} {at}\n{no_pick}prepare\n")?;
            let mut said = String::new();
            while said != "prepare: ok\n" {
                said.clear();
                if from.read_line(&mut said)? == 0 {
                    return Err(failed(&args, "it ended before the branch was locked"));
                }
            }
            self.ensure_at(branch, at)?;
            self.ensure_concluded()?;
            to.write_all(b"commit\n")?;
            Ok(())
        };
        let ran = talk_timeout("git", full, Some(self.0), &GIT_VARS, GIT_LIMIT, move_it);
        let (told, out) = ran.map_err(|e| failed(&args, e.to_string()))?;
        if !out.status.success() {
            return Err(failed(&args, String::from_utf8_lossy(&out.stderr).trim()));
        }
        told
    }

    fn ensure_concluded(&self) -> Result<(), CloudError> {
        let mut args = vec!["rev-list", "--no-walk", "--ignore-missing"];
        args.extend(["--glob=refs/shed-cloud/none/*", "MERGE_HEAD"]);
        args.extend(PICKS);
        if self.git(&args)?.is_empty() {
            return Ok(());
        }
        Err(unconcluded())
    }

    fn turn(&self, index: &Index, from: &str, to: &str) -> Result<(), CloudError> {
        self.ensure_free(index, from, to)?;
        let aside = Aside::make(index, self, from)?;
        let keep = ["checkout", "-q", "--detach", "--no-overwrite-ignore"];
        self.raw_with(&aside.vars(index)?, &[&keep[..], &[to, "--"]].concat())
            .map(drop)
    }

    fn checked_out(&self) -> Result<(String, Option<String>), CloudError> {
        let said = self.exact(&["rev-parse", "HEAD", "--symbolic-full-name", "HEAD"])?;
        let (head, name) = said.split_once('\n').unwrap_or((&said, ""));
        let branch = name.strip_prefix("refs/heads/").map(str::to_owned);
        Ok((head.to_owned(), branch))
    }

    fn ensure_at(&self, branch: &str, at: &str) -> Result<(), CloudError> {
        let (head, out) = self.checked_out()?;
        if out.as_deref() != Some(branch) {
            let out = out.map_or_else(|| "no branch".to_owned(), |o| format!("`{o}`"));
            return Err(CloudError::Other(format!(
                "the lane belongs to branch `{branch}`, and {out} is checked out"
            )));
        }
        if head != at {
            return Err(moved());
        }
        Ok(())
    }

    pub(crate) fn follows(&self, base: &str, head: &str) -> bool {
        self.descends(base, head).unwrap_or(false)
    }

    fn descends(&self, base: &str, head: &str) -> Result<bool, CloudError> {
        self.asks(&["merge-base", "--is-ancestor", base, head])
    }

    fn ensure_free(&self, index: &Index, from: &str, to: &str) -> Result<(), CloudError> {
        let said = self.raw(&[
            "diff",
            "--no-renames",
            "--name-status",
            "-z",
            "--diff-filter=AD",
            from,
            to,
        ])?;
        let (mut added, mut removed) = (BTreeSet::new(), BTreeSet::new());
        let mut words = said.split(|b| *b == 0);
        while let (Some(kind), Some(name)) = (words.next(), words.next()) {
            let changed = if kind == b"A" {
                &mut added
            } else {
                &mut removed
            };
            changed.insert(PathBuf::from(OsString::from_vec(name.to_vec())));
        }
        for path in &added {
            if let Some(taken) = self.taken(index, path, &removed)? {
                return Err(CloudError::Other(format!(
                    "{} is in the way, a local file git does not track",
                    taken.display()
                )));
            }
        }
        Ok(())
    }

    fn taken(
        &self,
        index: &Index,
        path: &Path,
        removed: &BTreeSet<PathBuf>,
    ) -> Result<Option<PathBuf>, CloudError> {
        let mut at = PathBuf::new();
        for part in path.components() {
            at.push(part);
            match fs::symlink_metadata(self.0.join(&at)) {
                Err(e) if e.kind() == ErrorKind::NotFound => return Ok(None),
                Err(e) => return Err(e.into()),
                Ok(m) if m.is_dir() => {}
                Ok(_) if removed.contains(&at) => return Ok(None),
                Ok(_) => return Ok(Some(at)),
            }
        }
        let inside = format!(":(literal){}", path_str(path)?);
        let args = ["ls-files", "-z", "--others", "--", &inside];
        let left = self.raw_with(&index.vars(), &args)?;
        Ok(names(&left).next())
    }

    /// Drops the kept refs whose commits `tip` holds.
    pub fn drop_merged(&self, tip: &str) -> Result<(), CloudError> {
        let (held, format) = (format!("--merged={tip}"), "--format=%(refname)");
        let merged = self.git(&["for-each-ref", &held, format, KEPT])?;
        for name in merged.lines() {
            self.git(&["update-ref", "-d", name])?;
        }
        Ok(())
    }

    /// What `head` has and lacks beside `base`; an error when either is not here.
    pub fn commits(&self, base: &str, head: &str) -> Result<Since, CloudError> {
        if head == base {
            return Ok(Since::default());
        }
        let range = format!("{base}...{head}");
        let said = self.git(&["rev-list", "--count", "--left-right", &range])?;
        let counts = said.split_once('\t').and_then(|(dropped, new)| {
            Some(Since {
                dropped: dropped.parse().ok()?,
                new: new.parse().ok()?,
            })
        });
        counts.ok_or_else(|| CloudError::Other(format!("parsing commit counts: {said}")))
    }

    /// Writes `text` to a plain relative `file` inside the worktree, rejecting `..`, absolute paths, and symlink escapes.
    pub fn place(&self, file: &str, text: &str) -> Result<(), CloudError> {
        let path = Path::new(file);
        let plain =
            !file.is_empty() && path.components().all(|c| matches!(c, Component::Normal(_)));
        if !plain {
            return Err(CloudError::UnsafePath(file.to_owned()));
        }
        let mut at: PathBuf = self.0.into();
        for part in path.components() {
            at.push(part);
            if fs::symlink_metadata(&at).is_ok_and(|m| m.file_type().is_symlink()) {
                return Err(CloudError::UnsafePath(file.to_owned()));
            }
        }
        if let Some(parent) = at.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::write(&at, text)?;
        Ok(())
    }
}

/// Builds the VM pre-flight script verifying zero host credentials exist on the machine.
#[must_use]
pub fn prepare_script(extra_checks: &[&str], forbid_paths: &[String]) -> String {
    let mut script = String::from(
        "set -eu\n\
         refuse() { echo \"this machine has $1\"; exit 1; }\n\
         ! gh auth status >/dev/null 2>&1 || refuse \"a GitHub login\"\n\
         for file in ~/.ssh/id_*; do [ ! -e \"$file\" ] || refuse \"a login file: $file\"; done\n",
    );
    for check in extra_checks {
        writeln!(script, "{check}").ok();
    }
    for rel in forbid_paths {
        let expanded = rel.strip_prefix("~/").unwrap_or(rel);
        let q = quote(expanded);
        writeln!(
            script,
            "[ ! -e \"$HOME/\"{} ] || refuse \"a login file: ~/{}\"",
            q,
            expanded.replace('"', "")
        )
        .ok();
    }
    script
}

/// Builds the remote shell script that unpacks `~/code.bundle` into `~/repo` with zero git remotes; `upstream` keeps the full name [`Tree::upstream`] gave it.
pub fn unpack_script(
    tree: &Tree<'_>,
    (branch, base): (&str, &str),
    upstream: Option<&str>,
) -> Result<String, CloudError> {
    let (name, email) = tree.author()?;
    let mut s = String::from("set -e\ngit init -q ~/repo\ncd ~/repo\n");
    writeln!(
        s,
        "git fetch -q ~/code.bundle HEAD\n\
         git checkout -q -b {} FETCH_HEAD\n\
         [ \"$(git rev-parse HEAD)\" = {} ]",
        quote(branch),
        quote(base),
    )
    .ok();
    if let Some(up) = upstream {
        let spec = quote(&format!("{up}:{up}"));
        writeln!(s, "git fetch -q ~/code.bundle {spec}").ok();
    }
    writeln!(
        s,
        "rm -f ~/code.bundle\n\
         git config user.name {}\n\
         git config user.email {}",
        quote(&name),
        quote(&email),
    )
    .ok();
    Ok(s)
}

const FREEZE: &str = r#"set -e
set -o pipefail
export LC_ALL=C
exec 2>&1
listed() {
  [ ! -d /proc/self ] || ls -l /proc/[0-9]*/cwd 2>/dev/null || true
  ps axeww -o pid= -o ppid= -o stat= -o command=
}
running() {
  listed | VM="$VM_MARK=$HOME" REPO="$(cd ~/repo 2>/dev/null && pwd -P)" SELF=$$ awk '
    /^l/ {
      if (!match($0, /\/proc\/[0-9]+\/cwd -> /)) next
      split(substr($0, RSTART), part, "/")
      at = substr($0, RSTART + RLENGTH) "/"
      if (ENVIRON["REPO"] != "" && index(at, ENVIRON["REPO"] "/") == 1) inside[part[3]]
      next
    }
    { up[$1] = $2; stat[$1] = $3 }
    index($0 " ", " " ENVIRON["VM"] " ") { agent[$1] }
    END {
      for (pid = ENVIRON["SELF"]; pid in up && !(pid in own); pid = up[pid]) own[pid]
      for (pid in inside) if (pid in up && !(pid in own)) agent[pid]
      do {
        more = 0
        for (pid in up) if (!(pid in agent) && !(pid in own) && up[pid] in agent) { agent[pid]; more = 1 }
      } while (more)
      for (pid in agent) if (stat[pid] !~ /^[TtXZ]/) print pid
    }'
}
freeze() {
  local agent
  for _ in 1 2 3 4 5; do
    agent=$(running) || { echo "the machine's processes could not be listed"; return 1; }
    [ -n "$agent" ] || return 0
    kill -STOP $agent 2>/dev/null || true
    sleep 0.2
  done
  echo "the agent could not be frozen, process" $agent "still runs"
  return 1
}
"#;

const UNSAVED_STEPS: &str = r#"missed=$(freeze) || [ -n "$missed" ]
work=$HOME/.shed-unsaved
tab=$'\t'
line_end=$'\n'
miss() { missed="${missed:+$missed; }$1"; }
plain=(-c core.hooksPath=/dev/null -c core.fsmonitor=false -c core.untrackedCache=false
  -c core.sparseCheckout=false -c core.quotePath=true -c core.ignoreStat=false)
git() { command git "${plain[@]}" "$@"; }
from_here() {
  local optional=
  case $path in ':(optional)'*) optional=':(optional)' path=${path#':(optional)'} ;; esac
  case $path in '' | [/~]* | '%(prefix)/'*) ;; *) path=$PWD/$path ;; esac
  path=$optional$path
}
core_settings() {
  local entry key path
  while IFS= read -r -d '' entry; do
    key=${entry%%"$line_end"*}
    case $key in core.*) ;; *) continue ;; esac
    if [ "$key" != "$entry" ]; then
      path=${entry#*"$line_end"}
      [ "$key" != core.excludesfile ] || from_here
      key="$key=$path"
    fi
    settings+=(-c "$key")
  done
}
exact() {
  local index=$1 top=$2
  shift 2
  GIT_DIR="$work/git" GIT_WORK_TREE="$top" GIT_INDEX_FILE="$work/$index" \
    GIT_OBJECT_DIRECTORY="$own/objects" GIT_ATTR_NOSYSTEM=1 \
    GIT_CONFIG_NOSYSTEM=1 GIT_CONFIG_GLOBAL=/dev/null command git "${settings[@]}" "${plain[@]}" \
    -c core.fileMode=true -c core.symlinks=true -c core.attributesFile=/dev/null \
    -c core.autocrlf=false -c core.eol=lf -c core.safecrlf=false "$@"
}
convert() {
  case $1 in
    never) echo '* -text -ident -filter !working-tree-encoding' ;;
    built-in) echo '* -filter' ;;
  esac > "$work/git/info/attributes"
}
changed() { git diff-tree -r --name-only "$1" "$2" | sort; }

staged_tree() {
  local entry file last='' sha stage
  export GIT_INDEX_FILE="$work/staged"
  cp "$own/index" "$work/staged" && git ls-files -s -z > "$work/entries" || return 1
  while IFS= read -r -d '' entry; do
    case $entry in *" 0$tab"*) continue ;; esac
    file=${entry#*"$tab"}
    read -r _ sha stage <<< "${entry%%"$tab"*}"
    [ "$file" = "$last" ] || printf '0 %s\t%s\0' "$sha" "$file" >> "$work/conflicts"
    [ "$stage" != 2 ] || printf '%s\0' "${entry/" 2$tab"/ 0$tab}" >> "$work/conflicts"
    last=$file
  done < "$work/entries"
  if [ -f "$work/conflicts" ]; then
    git update-index -z --index-info < "$work/conflicts" && git ls-files -s -z > "$work/entries" || return 1
  fi
  if [ "$sparse" = true ]; then
    git ls-files -v -z > "$work/flags" || return 1
    while IFS= read -r -d '' entry; do
      case $entry in [Ss]\ *) printf '%s\0' "${entry#* }" >> "$work/skipped" ;; esac
    done < "$work/flags"
  fi
  git write-tree
}
absent() {
  local file
  while IFS= read -r -d '' file; do
    [ -e "$file" ] || [ -L "$file" ] || printf '%s\0' "$file"
  done
}
start_over() {
  [ ! -f "$work/all" ] || rm "$work/all"
  exact all "$PWD" update-index -z --index-info < "$work/entries"
  if [ "$sparse" = true ]; then
    absent < "$work/skipped" | exact all "$PWD" update-index -z --skip-worktree --stdin
  fi
}
take() {
  local failed=
  if [ -n "$no_new" ] || [ ${#shut[@]} != 0 ]; then
    exact all "$PWD" add -u --ignore-errors || failed=1
  fi
  if [ -z "$no_new" ]; then
    exact all "$PWD" add -A --ignore-errors --no-warn-embedded-repo -- . "${shut[@]}" || failed=1
  fi
  [ -z "$failed" ] || echo "git add failed"
}
is_shut() {
  local one
  for one in "${shut[@]}"; do [ "$one" != "$1" ] || return 0; done
  return 1
}
leave_out() {
  local folder=":(top,exclude,literal)${1%/.gitignore}"
  case $1 in
    /*) no_new=1 ;;
    */.gitignore) is_shut "$folder" || shut+=("$folder") ;;
    *) no_new=1 ;;
  esac
}
look_through() {
  local line path why cannot="^warning: unable to access '(.*)': ([^']*)\$"
  while IFS= read -r line; do
    [ -n "$line" ] || continue
    if [[ $line =~ $cannot ]]; then
      path=${BASH_REMATCH[1]} why=${BASH_REMATCH[2]}
      case $path in
        /*) ;;
        .gitattributes | */.gitattributes) continue ;;
        .gitignore | */.gitignore) [ "$why" != "Too many levels of symbolic links" ] || continue ;;
      esac
      leave_out "$path"
      [ "$path" != "$work/git/info/exclude" ] || path=.git/info/exclude
      line="the ignore rules of $path, so new files they may cover are left out: $why"
    else
      case $line in
        "warning: could not open directory '"*) ;;
        "warning: "*) no_new=1 ;;
      esac
    fi
    unread=${unread:-$line}
  done
}
keep_reversible() {
  local tidy
  [ -n "$(exact all "$PWD" ls-files -- ':(glob)**/.gitattributes')" ] || return 0
  cp "$work/all" "$work/tidy"
  convert built-in
  exact tidy "$PWD" add --renormalize --ignore-errors . > /dev/null 2>&1 || true
  tidy=$(exact tidy "$PWD" write-tree)
  if [ "$tidy" != "$tree" ]; then
    mkdir "$work/out"
    git diff-tree -r -z --name-only "$tree" "$tidy" > "$work/names"
    exact tidy "$PWD" checkout-index -q -z --stdin --prefix="$work/out/" < "$work/names" || true
    convert never
    exact reread "$work/out" update-index -z --add --remove --stdin < "$work/names"
    {
      git diff-tree -r --name-only "$staged" "$tree"
      exact reread "$work/out" ls-files -s
      git diff-tree -r "$tree" "$tidy"
    } | awk -F '\t' '
      NF == 1 { new[$1]; next }
      !/^:/ { split($1, had, " "); out[$2] = had[2]; next }
      { split($1, was, " "); if ($2 in new && out[$2] == was[3]) print was[2] " " was[4] "\t" $2 }
    ' | exact all "$PWD" update-index --index-info
    tree=$(exact all "$PWD" write-tree)
  fi
}

cd ~/repo
[ ! -e "$work" ] || rm -rf "$work"
mkdir -p "$work/git/objects" "$work/git/refs" "$work/git/info"
at=$(git show -s --no-show-signature --format='%H%n%T%n%ct' HEAD)
{ read -r head; read -r was; read -r made; } <<< "$at"
own=.git
[ -d .git ] || own=$(git rev-parse --absolute-git-dir)
case $own in /*) ;; *) own=$PWD/$own ;; esac
sparse=
[ ! -e "$own/info/sparse-checkout" ] || sparse=$(command git config --type=bool core.sparseCheckout) || sparse=
settings=()
command git config --list -z > "$work/settings"
core_settings < "$work/settings"
echo 'ref: refs/heads/none' > "$work/git/HEAD"
[ ${#head} = 40 ] ||
  printf '[core]\nrepositoryFormatVersion = 1\n[extensions]\nobjectFormat = sha256\n' > "$work/git/config"
ln -s "$own/info/exclude" "$work/git/info/exclude"
convert never
: > "$work/skipped"
if ! staged=$(staged_tree 2> "$work/why"); then
  miss "staged versions could not be recovered: $(tail -n 1 "$work/why")"
  staged=$was
  rm -f "$work/staged" "$work/staged.lock"
  GIT_INDEX_FILE="$work/staged" git read-tree "$was"
  GIT_INDEX_FILE="$work/staged" git ls-files -s -z > "$work/entries"
  GIT_INDEX_FILE="$work/staged" git ls-files -z > "$work/skipped"
fi

shut=() no_new='' unread=''
while :; do
  rules="$no_new ${#shut[@]}"
  start_over
  take > "$work/said" 2>&1
  look_through < "$work/said"
  [ "$rules" != "$no_new ${#shut[@]}" ] || break
done
[ -z "$unread" ] || miss "not every file could be read: $unread"
tree=$(exact all "$PWD" write-tree)
[ "$tree" = "$staged" ] || keep_reversible
apart=
if [ "$staged" != "$tree" ] && [ "$staged" != "$was" ]; then
  changed "$was" "$staged" > "$work/apart"
  apart=$(changed "$staged" "$tree" | comm -12 "$work/apart" -)
fi
if [ -z "$apart" ] && [ "$tree" = "$was" ]; then
  echo "$head clean $missed"
  exit 0
fi
export GIT_AUTHOR_DATE="$made +0000"
export GIT_COMMITTER_DATE="$GIT_AUTHOR_DATE"
set -- -p "$head"
if [ -n "$apart" ]; then
  index=$(git commit-tree -p "$head" -m "$MESSAGE (as staged)" "$staged")
  set -- "$@" -p "$index"
fi
commit=$(git commit-tree "$@" -m "$MESSAGE" "$tree")
if [[ " $KEPT " != *" $commit "* ]]; then
  git update-ref "$REF" "$commit"
  git bundle create -q ~/back.bundle "$BASE..$REF"
fi
echo "$head $commit $missed"
"#;

pub(crate) fn freeze_script() -> String {
    format!("VM_MARK={VM_MARK}\n{FREEZE}freeze\n")
}

pub(crate) fn unsaved_script(base: &str, message: &str, kept: &[String]) -> String {
    let (message, base, kept) = (quote(message), quote(base), quote(&kept.join(" ")));
    format!(
        "VM_MARK={VM_MARK} REF={UNSAVED} MESSAGE={message} BASE={base} KEPT={kept}\n{FREEZE}{UNSAVED_STEPS}"
    )
}

pub(crate) struct Look {
    pub head: String,
    pub unsaved: Option<String>,
    pub missed: Option<String>,
}

impl Look {
    pub(crate) fn read(said: &str) -> Option<Self> {
        let mut words = said.lines().last()?.splitn(3, ' ');
        let head = words.next().filter(|w| is_commit(w))?.to_owned();
        let unsaved = match words.next()?.trim_end() {
            "clean" => None,
            commit if is_commit(commit) => Some(commit.to_owned()),
            _ => return None,
        };
        let missed = words.next().unwrap_or_default().trim();
        Some(Self {
            head,
            unsaved,
            missed: (!missed.is_empty()).then(|| missed.to_owned()),
        })
    }
}

pub fn path_str(path: &Path) -> Result<&str, CloudError> {
    path.to_str()
        .ok_or_else(|| CloudError::Other("path is not valid UTF-8".to_owned()))
}

#[must_use]
pub fn quote(word: &str) -> String {
    format!("'{}'", word.replace('\'', r"'\''"))
}

#[must_use]
pub fn is_commit(word: &str) -> bool {
    word.len() >= 40 && word.bytes().all(|b| b.is_ascii_hexdigit())
}
