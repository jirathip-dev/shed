use std::collections::BTreeSet;
use std::ffi::OsString;
use std::fmt::Write as _;
use std::fs::{self, File};
use std::io::ErrorKind;
use std::os::unix::ffi::OsStringExt as _;
use std::path::{Component, Path, PathBuf};
use std::time::Duration;

use shed_core::runner::sync::run_timeout;

use crate::error::CloudError;

const GIT_LIMIT: Duration = Duration::from_mins(2);

const KEPT: &str = "refs/shed-cloud/";

/// The ref that keeps `head` in the local repository until the branch holds it.
#[must_use]
pub fn kept(head: &str) -> String {
    format!("{KEPT}{head}")
}

fn moved() -> CloudError {
    CloudError::Other("the local worktree moved independently".to_owned())
}

/// The root of the git worktree that holds the folder `at`, and `at`'s path inside it (empty at the root).
pub fn locate(at: &Path) -> Result<(PathBuf, String), CloudError> {
    let ask = |what| {
        let mut said = Tree(at).raw(&["rev-parse", what])?;
        said.pop_if(|b| *b == b'\n');
        Ok::<_, CloudError>(PathBuf::from(OsString::from_vec(said)))
    };
    let (root, inside) = (ask("--show-toplevel")?, ask("--show-prefix")?);
    Ok((root, path_str(&inside)?.to_owned()))
}

/// Local git worktree helper for `git` workspace mode (hooks disabled, fsck enabled); its path is the worktree's root, as [`locate`] gives it.
pub struct Tree<'a>(pub &'a Path);

impl Tree<'_> {
    pub(crate) fn git(&self, args: &[&str]) -> Result<String, CloudError> {
        let said = self.raw(args)?;
        Ok(String::from_utf8_lossy(&said).trim().to_owned())
    }

    pub(crate) fn paths(&self, args: &[&str]) -> Result<BTreeSet<PathBuf>, CloudError> {
        let said = self.raw(args)?;
        let names = said.split(|b| *b == 0).filter(|name| !name.is_empty());
        Ok(names
            .map(|name| OsString::from_vec(name.to_vec()).into())
            .collect())
    }

    pub(crate) fn raw(&self, args: &[&str]) -> Result<Vec<u8>, CloudError> {
        let what = format!("git {}", args.first().copied().unwrap_or_default());
        let mut full = vec![
            "-c",
            "core.hooksPath=/dev/null",
            "-c",
            "fetch.fsckObjects=true",
        ];
        full.extend_from_slice(args);
        let out = run_timeout(
            "git",
            &full,
            Some(self.0),
            &[("GIT_TERMINAL_PROMPT", "0")],
            GIT_LIMIT,
        )
        .map_err(|e| CloudError::CommandFailed {
            command: what.clone(),
            message: e.to_string(),
        })?;
        if !out.status.success() {
            return Err(CloudError::CommandFailed {
                command: what,
                message: String::from_utf8_lossy(&out.stderr).trim().to_owned(),
            });
        }
        Ok(out.stdout)
    }

    pub fn head(&self) -> Result<String, CloudError> {
        self.git(&["rev-parse", "HEAD"])
    }

    pub fn branch(&self) -> Result<String, CloudError> {
        let branch = self.git(&["branch", "--show-current"])?;
        if branch.is_empty() {
            return Err(CloudError::Other(
                "the worktree is on a detached HEAD, not a branch".to_owned(),
            ));
        }
        Ok(branch)
    }

    pub fn author(&self) -> Result<(String, String), CloudError> {
        let name = self.git(&["config", "user.name"])?;
        let email = self.git(&["config", "user.email"])?;
        if name.is_empty() || email.is_empty() {
            return Err(CloudError::Other(
                "git user.name and user.email must be set".to_owned(),
            ));
        }
        Ok((name, email))
    }

    pub fn ensure_clean(&self) -> Result<(), CloudError> {
        let changed = self.git(&["status", "--porcelain", "--untracked-files=no"])?;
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
            self.git(&full).unwrap_or_default()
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

    /// Whether the branch already holds `commit`.
    #[must_use]
    pub fn has(&self, commit: &str) -> bool {
        self.follows(commit, "HEAD")
    }

    /// Fetches the bundle's `head` into the ref that keeps it, whatever state the worktree is in.
    pub fn keep(&self, from: &Path, head: &str) -> Result<(), CloudError> {
        let spec = format!("+HEAD:{}", kept(head));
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
                "copied commits do not match the VM HEAD".to_owned(),
            ));
        }
        Ok(())
    }

    /// Whether `head` is kept already.
    #[must_use]
    pub fn keeps(&self, head: &str) -> bool {
        self.git(&["rev-parse", "-q", "--verify", &kept(head)])
            .is_ok_and(|at| at == head)
    }

    /// Waits for the lock that lets one sync at a time move the worktree's branch.
    pub fn alone(&self) -> Result<File, CloudError> {
        let root = File::open(self.0)?;
        root.lock()?;
        Ok(root)
    }

    /// Moves a clean branch that is still at `at` to the kept `head`, which must fast-forward from `base`.
    pub fn forward(&self, at: &str, base: &str, head: &str) -> Result<(), CloudError> {
        self.ensure_at(at)?;
        self.ensure_clean()?;
        if !self.follows(base, head) {
            let why = "VM branch does not fast-forward from the sent commit";
            return Err(CloudError::Other(why.to_owned()));
        }
        self.ensure_free(head)?;
        if self.follows(at, head) {
            let ahead = ["merge", "-q", "--ff-only", "--no-overwrite-ignore", head];
            return self.git(&ahead).map(drop);
        }
        self.ensure_at(at)?;
        self.git(&["reset", "-q", "--keep", head])?;
        let left = self.git(&["rev-parse", "ORIG_HEAD"])?;
        if left != at {
            self.git(&["reset", "-q", "--keep", &left])?;
            return Err(moved());
        }
        Ok(())
    }

    fn ensure_at(&self, at: &str) -> Result<(), CloudError> {
        if self.head()? != at {
            return Err(moved());
        }
        Ok(())
    }

    pub(crate) fn follows(&self, base: &str, head: &str) -> bool {
        self.git(&["merge-base", "--is-ancestor", base, head])
            .is_ok()
    }

    fn ensure_free(&self, head: &str) -> Result<(), CloudError> {
        let changed = |kind| {
            let kind = format!("--diff-filter={kind}");
            let args = [
                "diff",
                "--no-renames",
                "--name-only",
                "-z",
                &kind,
                "HEAD",
                head,
            ];
            self.paths(&args)
        };
        let (added, removed) = (changed("A")?, changed("D")?);
        for path in &added {
            if let Some(taken) = self.taken(path, &removed)? {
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
        let mut left = self.paths(&["ls-files", "-z", "--others", "--", &inside])?;
        Ok(left.pop_first())
    }

    /// Drops the kept refs whose commits the branch holds.
    pub fn drop_merged(&self) -> Result<(), CloudError> {
        let format = "--format=%(refname)";
        let merged = self.git(&["for-each-ref", "--merged=HEAD", format, KEPT])?;
        for name in merged.lines() {
            self.git(&["update-ref", "-d", name])?;
        }
        Ok(())
    }

    pub fn commits(&self, base: &str) -> Result<usize, CloudError> {
        let range = format!("{base}..HEAD");
        self.git(&["rev-list", "--count", &range])?
            .parse()
            .map_err(|e| CloudError::Other(format!("parsing commit count: {e}")))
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
    base: &str,
    upstream: Option<&str>,
) -> Result<String, CloudError> {
    let (name, email) = tree.author()?;
    let branch = tree.branch()?;
    let mut s = String::from("set -e\ngit init -q ~/repo\ncd ~/repo\n");
    writeln!(
        s,
        "git fetch -q ~/code.bundle HEAD\n\
         git checkout -q -b {} FETCH_HEAD\n\
         [ \"$(git rev-parse HEAD)\" = {} ]",
        quote(&branch),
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
