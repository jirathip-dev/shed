use std::fmt::Write as _;
use std::fs::{self, Metadata, Permissions};
use std::io::{self, ErrorKind};
use std::os::unix::fs::{MetadataExt as _, PermissionsExt as _};
use std::path::{Path, PathBuf};

use shed_proto::{Provider, RpcError};

use super::reading::hold;
use super::{DEFAULT, Store, bad, io, replaced, valid};
use crate::keys::random_hex;

const GONE: &str = "gone";
const BY: usize = 8;

fn left_by_a_removal(path: &Path) -> bool {
    let name = path.file_name().and_then(|n| n.to_str());
    let parts: Vec<_> = name.into_iter().flat_map(|n| n.split('.')).collect();
    let (name, by, token) = match parts[..] {
        [name, by, GONE] => (name, by, false),
        [name, "token", by, GONE] => (name, by, true),
        _ => return false,
    };
    let hex = |b: u8| b.is_ascii_digit() || (b'a'..=b'f').contains(&b);
    valid(name) && by.len() == BY * 2 && by.bytes().all(hex) && !(token && path.is_dir())
}

fn within(path: &Path, folder: &Metadata) -> bool {
    let is = |at: &Path| {
        fs::metadata(at).is_ok_and(|m| (m.dev(), m.ino()) == (folder.dev(), folder.ino()))
    };
    path.ancestors().any(is)
}

fn unlock(dir: &Path) {
    fs::set_permissions(dir, Permissions::from_mode(0o700)).ok();
    for entry in fs::read_dir(dir).into_iter().flatten().flatten() {
        if entry.file_type().is_ok_and(|t| t.is_dir()) {
            unlock(&entry.path());
        }
    }
}

fn delete(path: &Path) -> io::Result<()> {
    if !fs::symlink_metadata(path)?.is_dir() {
        return fs::remove_file(path);
    }
    fs::remove_dir_all(path).or_else(|_| {
        unlock(path);
        fs::remove_dir_all(path)
    })
}

pub(super) struct Aside(Vec<(PathBuf, PathBuf)>);

impl Aside {
    pub(super) fn of(paths: &[PathBuf]) -> Result<Self, RpcError> {
        let by = random_hex(BY)?;
        let mut aside = Self(Vec::new());
        for path in paths {
            let mut to = path.clone().into_os_string();
            to.push(format!(".{by}.going"));
            match fs::rename(path, &to) {
                Ok(()) => aside.0.push((path.clone(), to.into())),
                Err(e) if e.kind() == ErrorKind::NotFound => {}
                Err(e) => return Err(aside.back(io(path)(e))),
            }
        }
        Ok(aside)
    }

    pub(super) fn back(self, mut why: RpcError) -> RpcError {
        for (path, aside) in self.0 {
            if let Err(e) = fs::rename(&aside, &path) {
                let (path, aside) = (path.display(), aside.display());
                write!(why.message, "; {path} is kept as {aside}: {e}").ok();
            }
        }
        why
    }

    pub(super) fn discard(self) -> Vec<PathBuf> {
        let left = self.0.into_iter().filter_map(|(_, going)| {
            let gone = going.with_extension(GONE);
            let at = fs::rename(&going, &gone).map_or(going, |()| gone);
            delete(&at).is_err().then_some(at)
        });
        left.collect()
    }
}

impl Store {
    /// Removes the account with `id` and gives what [`Store::sweep`] has yet to delete; refused when it is gone or replaced, and one that cannot be moved aside stays whole.
    pub fn remove(
        &self,
        provider: &Provider,
        name: &str,
        id: Option<&str>,
    ) -> Result<Vec<PathBuf>, RpcError> {
        if name == DEFAULT {
            return Err(bad(
                "default is the CLI's own folder; shed does not remove it",
            ));
        }
        let held = hold();
        self.folder(provider, name)?;
        if !self.is_still(&self.saved()?, provider, name, id) {
            return Err(replaced(provider, name));
        }
        let token = self.token_file(provider, name);
        if token.is_dir() {
            return Err(bad(format!("{} is no token file", token.display())));
        }
        let folder = (provider.config_dir_var.is_some()).then(|| self.entry(provider, name));
        let ours: Vec<_> = [token].into_iter().chain(folder).collect();
        let aside = Aside::of(&ours)?;
        let key = format!("{}/{name}", provider.agent);
        let dropped = self.write(&held, |all| {
            all.remove(&key);
        });
        if let Err(why) = dropped {
            return Err(aside.back(why));
        }
        drop(held);
        Ok(aside.discard())
    }

    fn adopted(&self) -> io::Result<Vec<PathBuf>> {
        let mut all = Vec::new();
        for agent in fs::read_dir(&self.root)? {
            let agent = agent?;
            if !agent.file_type()?.is_dir() {
                continue;
            }
            for entry in fs::read_dir(agent.path())? {
                let link = entry?.path();
                if let Ok(to) = fs::read_link(&link) {
                    all.push(fs::canonicalize(&link).unwrap_or(to));
                }
            }
        }
        Ok(all)
    }

    fn clear(&self, left: &Path) -> io::Result<()> {
        let _held = hold();
        let meta = fs::symlink_metadata(left)?;
        if meta.is_dir() && self.adopted()?.iter().any(|to| within(to, &meta)) {
            return Ok(());
        }
        delete(left)
    }

    /// Deletes what removals of `provider`'s accounts left behind, but no folder an account has adopted.
    pub fn sweep(&self, provider: &Provider) {
        let dir = self.root.join(&provider.agent);
        for entry in fs::read_dir(dir).into_iter().flatten().flatten() {
            let path = entry.path();
            if left_by_a_removal(&path) {
                self.clear(&path).ok();
            }
        }
    }
}
