use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};

use serde::Deserialize;

use crate::error::CloudError;
use crate::workspace::{Tree, is_commit, path_str, quote};

const LOCKS: &str = ":(glob)**/Cargo.lock";

pub(crate) const COPIES: &str = ".shed-repos";

#[derive(Default, Deserialize)]
#[serde(default)]
struct Lock {
    package: Vec<Package>,
    patch: Patch,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct Patch {
    unused: Vec<Package>,
}

#[derive(Deserialize)]
struct Package {
    source: Option<String>,
}

struct Pin {
    address: String,
    path: PathBuf,
    asked: Option<String>,
    commit: String,
}

impl Pin {
    fn of(source: &str) -> Option<Self> {
        let (from, commit) = source.strip_prefix("git+")?.split_once('#')?;
        let (address, query) = from.split_once('?').unwrap_or((from, ""));
        let after = address
            .strip_prefix("ssh://")
            .or_else(|| address.strip_prefix("file://"))?;
        let path = decode(after.get(after.find('/')?..)?)?;
        let asked = match query.split_once('=') {
            Some(("branch", name)) => Some(format!("refs/heads/{}", decode(name)?)),
            Some(("tag", name)) => Some(format!("refs/tags/{}", decode(name)?)),
            Some((_, rev)) => decode(rev).filter(|rev| rev.starts_with("refs/")),
            None => Some("HEAD".to_owned()),
        };
        is_commit(commit).then(|| Self {
            address: address.to_owned(),
            path: path.into(),
            asked,
            commit: commit.to_owned(),
        })
    }
}

pub(crate) struct Shared {
    path: PathBuf,
    stems: BTreeSet<String>,
    refs: BTreeMap<String, String>,
    first: String,
}

impl Shared {
    fn add(&mut self, pin: Pin) -> Result<(), CloudError> {
        let tree = Tree(&self.path);
        let look = format!("{}^{{commit}}", pin.commit);
        tree.git(&["cat-file", "-e", &look]).map_err(|e| {
            let at = self.path.display();
            CloudError::Shared(format!(
                "{at} does not give commit {}, which this project's Cargo.lock needs: {e}",
                pin.commit
            ))
        })?;
        let stem = pin.address.trim_end_matches('/');
        let stem = stem.strip_suffix(".git").unwrap_or(stem);
        self.stems.insert(stem.to_owned());
        let sent = format!("refs/heads/shed-sent-{}", pin.commit);
        self.refs.insert(sent, pin.commit.clone());
        let Some(name) = pin.asked else {
            return Ok(());
        };
        match self.refs.get(&name) {
            Some(had) if tree.follows(&pin.commit, had) => {}
            Some(had) if !tree.follows(had, &pin.commit) => {
                return Err(CloudError::Shared(format!(
                    "this project's Cargo.lock files need {name} of {} at two commits, {had} and {}, and neither holds the other",
                    self.path.display(),
                    pin.commit
                )));
            }
            _ => {
                self.refs.insert(name, pin.commit);
            }
        }
        Ok(())
    }

    fn head(&self) -> &str {
        self.refs.get("HEAD").unwrap_or(&self.first)
    }

    pub(crate) fn pack(&self, folder: &Path, bundle: &Path) -> Result<(), CloudError> {
        let ask = [
            "rev-parse",
            "--path-format=absolute",
            "--git-path",
            "objects",
        ];
        let objects = Tree(&self.path).git(&ask)?;
        fs::create_dir_all(folder)?;
        let copy = Tree(folder);
        copy.git(&["init", "-q", "--bare", "."])?;
        let info = folder.join("objects/info");
        fs::create_dir_all(&info)?;
        fs::write(info.join("alternates"), format!("{objects}\n"))?;
        for (name, commit) in &self.refs {
            copy.git(&["update-ref", "--no-deref", name, commit])?;
        }
        copy.git(&["update-ref", "--no-deref", "HEAD", self.head()])?;
        copy.git(&["bundle", "create", "-q", path_str(bundle)?, "--all"])
            .map(drop)
    }

    pub(crate) fn unpack_script(&self, nth: usize, bundle: &str) -> String {
        let mut s = format!(
            "set -e\n\
             copy=\"$HOME/{COPIES}/{nth}.git\"\n\
             git init -q --bare \"$copy\"\n\
             git -C \"$copy\" fetch -q \"$HOME/{bundle}\" '+refs/*:refs/*'\n\
             git -C \"$copy\" update-ref --no-deref HEAD {}\n\
             rm -f \"$HOME/{bundle}\"\n",
            quote(self.head())
        );
        for stem in &self.stems {
            for address in [stem.clone(), format!("{stem}.git")] {
                let address = quote(&address);
                writeln!(
                    s,
                    "git config --global --add \"url.$copy.insteadOf\" {address}"
                )
                .ok();
            }
        }
        s
    }
}

pub(crate) fn find(tree: &Tree<'_>, listed: &[PathBuf]) -> Result<Vec<Shared>, CloudError> {
    let allowed: BTreeSet<_> = listed.iter().filter_map(|p| repository(p)).collect();
    let mut found = BTreeMap::<PathBuf, Shared>::new();
    let mut refused = BTreeSet::new();
    for lock in tree.paths(&["ls-files", "-z", "--", LOCKS])? {
        let blob = format!("HEAD:{}", path_str(&lock)?);
        let text = tree.raw(&["cat-file", "blob", &blob])?;
        for pin in pins(&text) {
            let Some(path) = repository(&pin.path) else {
                if listed.contains(&pin.path) {
                    let at = pin.path.display();
                    let why =
                        format!("[cloud] shared_repos lists {at}, which is no git repository");
                    return Err(CloudError::Shared(why));
                }
                continue;
            };
            if !allowed.contains(&path) {
                refused.insert(path.display().to_string());
                continue;
            }
            let shared = found.entry(path).or_insert_with_key(|path| Shared {
                path: path.clone(),
                stems: BTreeSet::new(),
                refs: BTreeMap::new(),
                first: pin.commit.clone(),
            });
            shared.add(pin)?;
        }
    }
    if refused.is_empty() {
        return Ok(found.into_values().collect());
    }
    let names: Vec<_> = refused.into_iter().collect();
    Err(CloudError::Shared(format!(
        "this project's Cargo.lock needs git repositories of this host that no VM may get yet: {}; list them in [cloud] shared_repos to send copies of them, or run without --cloud",
        names.join(", ")
    )))
}

fn pins(lock: &[u8]) -> Vec<Pin> {
    let lock = std::str::from_utf8(lock).ok();
    let lock: Lock = lock
        .and_then(|text| toml::from_str(text).ok())
        .unwrap_or_default();
    let all = lock.package.into_iter().chain(lock.patch.unused);
    all.filter_map(|p| Pin::of(&p.source?)).collect()
}

pub(crate) fn repository(path: &Path) -> Option<PathBuf> {
    let mut named = path.as_os_str().to_owned();
    named.push(".git");
    let holds = |at: &Path| {
        at.join(".git").exists() || (at.join("HEAD").is_file() && at.join("objects").is_dir())
    };
    let at = [path.to_owned(), named.into()]
        .into_iter()
        .find(|p| holds(p));
    fs::canonicalize(at?).ok()
}

fn decode(text: &str) -> Option<String> {
    let mut plain = Vec::with_capacity(text.len());
    let mut rest = text.as_bytes();
    while let Some((&byte, after)) = rest.split_first() {
        let coded = after.split_at_checked(2).filter(|_| byte == b'%');
        let coded = coded.and_then(|(hex, after)| {
            let hex = std::str::from_utf8(hex).ok()?;
            Some((u8::from_str_radix(hex, 16).ok()?, after))
        });
        let (byte, after) = coded.unwrap_or((byte, after));
        plain.push(byte);
        rest = after;
    }
    String::from_utf8(plain).ok()
}
