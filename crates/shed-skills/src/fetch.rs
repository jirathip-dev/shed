use std::fs;
use std::io;
use std::path::Path;

use crate::{Commit, Error, Name};

/// The one thing the crate asks of its caller: run git.
pub trait Git {
    fn git(&self, dir: &Path, args: &[&str]) -> io::Result<String>;
}

/// How a library reaches a git source: the caller's git and a scratch folder, emptied and removed.
pub struct Fetch<'a> {
    /// Runs git.
    pub git: &'a dyn Git,
    /// The scratch folder.
    pub work: &'a Path,
}

fn at_pin(fetch: &Fetch<'_>, url: &str, commit: &Commit, name: &Name) -> Result<String, String> {
    let git = |args: &[&str]| fetch.git.git(fetch.work, args).map_err(|e| e.to_string());
    let head = git(&["init", "--quiet"])
        .and_then(|_| git(&["fetch", "--quiet", "--depth", "1", url, commit.as_ref()]))
        .and_then(|_| git(&["rev-parse", "FETCH_HEAD"]))
        .map_err(|e| format!("no reviewed commit {commit}: {e}"))?;
    if head.trim() != commit.as_ref() {
        return Err(format!(
            "answered {} for reviewed commit {commit}",
            head.trim()
        ));
    }
    git(&["show", &format!("FETCH_HEAD:skills/{name}/SKILL.md")])
        .map_err(|_| format!("no skills/{name}/SKILL.md at {commit}"))
}

pub(crate) fn pinned(
    fetch: &Fetch<'_>,
    url: &str,
    commit: &Commit,
    name: &Name,
) -> Result<String, Error> {
    let work = fetch.work;
    fs::remove_dir_all(work).ok();
    fs::create_dir_all(work).map_err(|source| Error::Io {
        path: work.to_owned(),
        source,
    })?;
    let got = at_pin(fetch, url, commit, name);
    fs::remove_dir_all(work).ok();
    got.map_err(|why| Error::Fetch {
        url: url.to_owned(),
        why,
    })
}
