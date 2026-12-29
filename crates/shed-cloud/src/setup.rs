use std::collections::{BTreeSet, VecDeque};
use std::ffi::{OsStr, OsString};
use std::fs;
use std::io::{ErrorKind, Read as _};
use std::os::unix::ffi::OsStrExt as _;
use std::os::unix::fs::MetadataExt as _;
use std::path::{Component, Path, PathBuf};
use std::time::Duration;

use serde::Deserialize;

use crate::error::CloudError;
use crate::provider::{Provider, tail};
use crate::shared::repository;
use crate::workspace::{Tree, locate, path_str};

const SENT: &str = "shed-setup";
const FAILED: i32 = 45;
const MOST_LINKS: usize = 40;

/// The script a repository's owner has run on each new VM before its agent starts (`[[cloud.setup]]`).
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Setup {
    /// The git repository of this host it is for; its worktrees count too.
    pub repo: PathBuf,
    /// The script, a file of this host outside that repository, with no other hard link.
    pub script: PathBuf,
    #[serde(default = "ten_minutes")]
    pub timeout_secs: u64,
}

fn ten_minutes() -> u64 {
    600
}

pub(crate) struct Script {
    named: PathBuf,
    text: Vec<u8>,
    pub(crate) limit: Duration,
}

pub(crate) fn find(folder: &Path, setups: &[Setup]) -> Result<Option<Script>, CloudError> {
    if setups.is_empty() {
        return Ok(None);
    }
    look(folder, setups).map_err(|e| match e {
        CloudError::Setup(_) => e,
        e => CloudError::Setup(format!(
            "[[cloud.setup]] cannot be checked for {}: {e}",
            folder.display()
        )),
    })
}

fn look(folder: &Path, setups: &[Setup]) -> Result<Option<Script>, CloudError> {
    let own = match Repo::of(folder) {
        Ok(own) => own,
        Err(_) if !in_repository(folder)? => return Ok(None),
        Err(e) => return Err(e),
    };
    let (mut mine, here) = (None, fs::canonicalize(folder)?);
    for setup in setups {
        let at = setup.repo.display();
        let repo = repository(&setup.repo).ok_or_else(|| {
            CloudError::Setup(format!(
                "[[cloud.setup]] names the repo {at}, which is no git repository"
            ))
        })?;
        let is_own = repo == here || Repo::of(&repo)?.common == own.common;
        if is_own && mine.replace(setup).is_some() {
            let why = format!("[[cloud.setup]] names the repo {at} more than once");
            return Err(CloudError::Setup(why));
        }
    }
    let Some(setup) = mine else {
        return Ok(None);
    };
    Ok(Some(Script {
        named: setup.script.clone(),
        text: outside(&setup.script, &own, &folders(folder, &own)?)?,
        limit: Duration::from_secs(setup.timeout_secs),
    }))
}

struct Repo {
    common: PathBuf,
    in_tree: bool,
}

impl Repo {
    fn of(folder: &Path) -> Result<Self, CloudError> {
        let ask = [
            "rev-parse",
            "--path-format=absolute",
            "--git-common-dir",
            "--is-inside-work-tree",
        ];
        let said = Tree(folder).raw(&ask)?;
        let (path, in_tree) = match said.strip_suffix(b"\ntrue\n") {
            Some(path) => (path, true),
            None => (said.strip_suffix(b"\nfalse\n").unwrap_or(&said), false),
        };
        Ok(Self {
            common: fs::canonicalize(OsStr::from_bytes(path))?,
            in_tree,
        })
    }
}

fn in_repository(folder: &Path) -> Result<bool, CloudError> {
    for at in fs::canonicalize(folder)?.ancestors() {
        let bare = present(&at.join("objects"))?
            && (present(&at.join("HEAD"))? || present(&at.join("refs"))?);
        if bare || present(&at.join(".git"))? {
            return Ok(true);
        }
    }
    Ok(false)
}

fn present(path: &Path) -> Result<bool, CloudError> {
    match fs::symlink_metadata(path) {
        Ok(_) => Ok(true),
        Err(e) if matches!(e.kind(), ErrorKind::NotFound | ErrorKind::NotADirectory) => Ok(false),
        Err(e) => Err(e.into()),
    }
}

type FileId = (u64, u64);

fn folders(folder: &Path, own: &Repo) -> Result<BTreeSet<FileId>, CloudError> {
    let said = Tree(folder).raw(&["worktree", "list", "--porcelain", "-z"])?;
    let trees = said.split(|b| *b == 0);
    let trees = trees.filter_map(|line| line.strip_prefix(b"worktree "));
    let trees = trees.map(|path| PathBuf::from(OsStr::from_bytes(path)));
    let checkout = own.in_tree.then(|| locate(folder)).transpose()?;
    let checkout = checkout.map(|(root, _)| root);
    let mut ids = BTreeSet::new();
    for path in trees.chain(checkout).chain([own.common.clone()]) {
        match fs::metadata(&path) {
            Ok(m) => {
                ids.insert((m.dev(), m.ino()));
            }
            Err(e) if e.kind() == ErrorKind::NotFound => {}
            Err(e) => return Err(e.into()),
        }
    }
    Ok(ids)
}

fn outside(script: &Path, own: &Repo, folders: &BTreeSet<FileId>) -> Result<Vec<u8>, CloudError> {
    let named = script.display();
    let refuse = |why: String| CloudError::Setup(format!("the setup script {named} {why}"));
    let parts = |path: &Path| -> Vec<OsString> {
        let parts = path.components().map(Component::as_os_str);
        parts.map(OsStr::to_owned).collect()
    };
    let mut left = VecDeque::from(parts(script));
    let (mut at, mut links) = (PathBuf::from("/"), 0);
    while let Some(part) = left.pop_front() {
        if part == ".." {
            at.pop();
            continue;
        }
        let next = at.join(&part);
        let meta =
            fs::symlink_metadata(&next).map_err(|e| refuse(format!("cannot be read: {e}")))?;
        let checkout = meta.is_dir() && present(&next.join(".git"))?;
        if folders.contains(&(meta.dev(), meta.ino()))
            || (checkout && Repo::of(&next)?.common == own.common)
        {
            let why = "is reached through its own repository, which a lane can change";
            return Err(refuse(why.to_owned()));
        }
        if meta.is_symlink() {
            links += 1;
            if links > MOST_LINKS {
                return Err(refuse("has too many symbolic links".to_owned()));
            }
            for part in parts(&fs::read_link(&next)?).into_iter().rev() {
                left.push_front(part);
            }
        } else {
            at = next;
        }
    }
    if !fs::metadata(&at)?.is_file() {
        return Err(refuse("is no file".to_owned()));
    }
    let mut text = Vec::new();
    let meta = fs::File::open(&at)
        .and_then(|mut file| file.read_to_end(&mut text).and_then(|_| file.metadata()))
        .map_err(|e| refuse(format!("cannot be read: {e}")))?;
    if meta.nlink() > 1 {
        let why = "has another hard link, through which a lane may change it; name a copy of it";
        return Err(refuse(why.to_owned()));
    }
    Ok(text)
}

impl Script {
    pub(crate) fn run<P: Provider>(
        &self,
        provider: &P,
        (id, check): (&str, &str),
        scratch: &Path,
        (copy, step): (Duration, Duration),
    ) -> Result<(), CloudError> {
        fs::write(scratch, &self.text)?;
        let sent = provider.scp(path_str(scratch)?, &format!("{id}:{SENT}"), copy);
        fs::remove_file(scratch)?;
        sent?;
        let run = format!(
            "cd && chmod u+x {SENT} || exit 1\n\
             ./{SENT} </dev/null >{SENT}.log 2>&1\n\
             echo $? >{SENT}.code"
        );
        let cut = match provider.exec(id, &run, self.limit) {
            Ok((0, _)) => None,
            Ok((code, _)) => Some(format!("its call exited {code}")),
            Err(e) => Some(e.to_string()),
        };
        let ended = cut.is_none();
        let look = format!(
            "cd || exit 1\n\
             code=$(cat {SENT}.code 2>/dev/null)\n\
             if [ \"$code\" != 0 ] || ! {ended}; then echo \"$code\"; tail -c 2000 {SENT}.log; exit {FAILED}; fi\n\
             rm -f {SENT} {SENT}.log {SENT}.code\n\
             {check}"
        );
        let (code, said) = provider.exec(id, &look, step)?;
        if code == 0 && ended {
            return Ok(());
        }
        if code != FAILED {
            return Err(self.failed(&format!("left the VM unfit: {}", tail(&said))));
        }
        let (exit, last) = said.split_once('\n').unwrap_or_default();
        let secs = self.limit.as_secs();
        let how = match (exit, cut) {
            ("", None) => format!("did not end (timeout_secs = {secs})"),
            ("", Some(why)) => format!("did not end (timeout_secs = {secs}; {why})"),
            ("0", Some(why)) => format!("was cut off (timeout_secs = {secs}; {why})"),
            (exit, _) => format!("exited {exit}"),
        };
        Err(self.failed(&match tail(last).as_str() {
            "" => format!("{how} and printed nothing"),
            last => format!("{how}: {last}"),
        }))
    }

    fn failed(&self, how: &str) -> CloudError {
        CloudError::SetupFailed(format!("the setup script {} {how}", self.named.display()))
    }
}
