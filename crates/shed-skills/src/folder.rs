use std::ffi::OsStr;
use std::fs;
use std::io::{self, Write as _};
use std::os::unix::fs::OpenOptionsExt as _;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use serde::{Serialize, Serializer};

use crate::{Error, Flaw, Limit, MAX, Name, Skill, skill::Entry};

/// A repo's skill folder, from its root.
pub const REPO: &str = ".agents/skills";

/// One agent's skill folder: its path and the description limit its caller chose.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Folder {
    path: PathBuf,
    limit: Limit,
}

/// A folder's skills, by name, and each file that is not one.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct Listing {
    /// The valid skills, at most [`MAX`].
    pub skills: Vec<Entry>,
    /// The files refused, with why.
    pub refused: Vec<Refused>,
}

/// A file in a folder that is not a skill.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Refused {
    /// The `SKILL.md`, or the link that points nowhere.
    pub path: PathBuf,
    /// Why it is refused.
    #[serde(serialize_with = "as_text")]
    pub why: Flaw,
}

fn as_text<S: Serializer>(why: &Flaw, s: S) -> Result<S::Ok, S::Error> {
    s.collect_str(why)
}

fn io_at(path: &Path) -> impl FnOnce(io::Error) -> Error + '_ {
    move |source| Error::Io {
        path: path.to_owned(),
        source,
    }
}

fn dead(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok_and(|m| m.file_type().is_symlink())
        && fs::metadata(path).is_err()
}

enum Found {
    Skill(Name, PathBuf, String),
    Refused(Refused),
    Nothing,
}

impl Folder {
    /// The folder at `path`, its descriptions held to `limit`.
    pub fn at(path: impl Into<PathBuf>, limit: Limit) -> Self {
        Self {
            path: path.into(),
            limit,
        }
    }

    /// [`REPO`] under the nearest folder at or above `start` that holds `.git`, at [`Limit::CrossAgent`].
    pub fn of_repo(start: &Path) -> Result<Self, Error> {
        let root = start.ancestors().find(|d| d.join(".git").exists());
        let root = root.ok_or_else(|| Error::NoRepo {
            start: start.to_owned(),
        })?;
        Ok(Self::at(root.join(REPO), Limit::CrossAgent))
    }

    /// The folder's path, as its caller named it.
    #[must_use]
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// The description limit its caller chose.
    #[must_use]
    pub fn limit(&self) -> Limit {
        self.limit
    }

    pub(crate) fn file(&self, name: &Name) -> PathBuf {
        self.path.join(name.as_ref()).join("SKILL.md")
    }

    fn find(&self, entry: &OsStr) -> Result<Found, Error> {
        let path = self.path.join(entry);
        let refused = |path: PathBuf, why| Ok(Found::Refused(Refused { path, why }));
        if let Ok(meta) = fs::symlink_metadata(&path)
            && meta.file_type().is_symlink()
            && fs::metadata(&path).is_err()
        {
            return refused(path, Flaw::DeadLink);
        }
        let file = path.join("SKILL.md");
        let file_meta = match fs::symlink_metadata(&file) {
            Ok(meta) if meta.file_type().is_symlink() => match fs::metadata(&file) {
                Ok(target) => target,
                Err(_) => return refused(file, Flaw::DeadLink),
            },
            Ok(meta) => meta,
            Err(_) => return Ok(Found::Nothing),
        };
        if !file_meta.is_file() {
            return Ok(Found::Nothing);
        }
        let Some(name) = entry.to_str().and_then(|n| n.parse().ok()) else {
            return refused(file, Flaw::FolderName);
        };
        let text = fs::read_to_string(&file).map_err(io_at(&file))?;
        Ok(Found::Skill(name, file, text))
    }

    /// The folder's valid skills by name, at most [`MAX`], and each file refused with why; no folder is an empty list.
    pub fn list(&self) -> Result<Listing, Error> {
        let entries = match fs::read_dir(&self.path) {
            Ok(entries) => entries,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Listing::default()),
            Err(e) => return Err(io_at(&self.path)(e)),
        };
        let mut names = Vec::new();
        for entry in entries {
            names.push(entry.map_err(io_at(&self.path))?.file_name());
        }
        names.sort();
        let mut listing = Listing::default();
        for entry in names {
            match self.find(&entry)? {
                Found::Skill(name, path, text) => match Skill::parse(name, &text, self.limit) {
                    Ok(s) if listing.skills.len() < MAX => listing.skills.push(s.entry()),
                    Ok(_) => listing.refused.push(Refused {
                        path,
                        why: Flaw::OverLimit,
                    }),
                    Err(why) => listing.refused.push(Refused { path, why }),
                },
                Found::Refused(r) => listing.refused.push(r),
                Found::Nothing => {}
            }
        }
        Ok(listing)
    }

    /// The skill `name`, its body included.
    pub fn read(&self, name: &Name) -> Result<Skill, Error> {
        let dir = self.path.join(name.as_ref());
        let file = dir.join("SKILL.md");
        for path in [&dir, &file] {
            if dead(path) {
                return Err(Error::Flawed {
                    path: path.clone(),
                    why: Flaw::DeadLink,
                });
            }
        }
        if !file.is_file() {
            return Err(Error::NoSkill {
                name: name.clone(),
                folder: self.path.clone(),
            });
        }
        let text = fs::read_to_string(&file).map_err(io_at(&file))?;
        Skill::parse(name.clone(), &text, self.limit)
            .map_err(|why| Error::Flawed { path: file, why })
    }

    fn raw(&self, name: &Name) -> Result<String, Error> {
        let file = self.file(name);
        match fs::read_to_string(&file) {
            Ok(text) => Ok(text),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Err(Error::NoSkill {
                name: name.clone(),
                folder: self.path.clone(),
            }),
            Err(e) => Err(io_at(&file)(e)),
        }
    }

    /// Checks `skill` as a new skill, or as the edit of the skill `replaces`; the raw text of the file it replaces (empty for a new one).
    pub fn check(&self, skill: &Skill, replaces: Option<&Name>) -> Result<String, Error> {
        let chars = skill.description().chars().count();
        if chars > self.limit.chars() {
            return Err(Error::Flawed {
                path: self.file(skill.name()),
                why: Flaw::DescriptionLong {
                    chars,
                    limit: self.limit,
                },
            });
        }
        let old = replaces.map(|r| self.raw(r)).transpose()?;
        let taken = fs::symlink_metadata(self.path.join(skill.name().as_ref())).is_ok();
        if replaces != Some(skill.name()) && taken {
            return Err(Error::Taken(skill.name().clone()));
        }
        if replaces.is_none() {
            let count = match fs::read_dir(&self.path) {
                Ok(entries) => entries.count(),
                Err(e) if e.kind() == io::ErrorKind::NotFound => 0,
                Err(e) => return Err(io_at(&self.path)(e)),
            };
            if count >= MAX {
                let listing = self.list()?;
                if listing.skills.len() + listing.refused.len() >= MAX {
                    return Err(Error::Full);
                }
            }
        }
        Ok(old.unwrap_or_default())
    }

    /// Saves `skill` as a new skill, or as the edit of the skill `replaces`, which may rename it.
    pub fn save(&self, skill: &Skill, replaces: Option<&Name>) -> Result<(), Error> {
        self.check(skill, replaces)?;
        let dir = self.path.join(skill.name().as_ref());
        fs::create_dir_all(&dir).map_err(io_at(&dir))?;
        write(&dir.join("SKILL.md"), skill.file().as_bytes())?;
        match replaces {
            Some(old) if old != skill.name() => self.remove(old),
            _ => Ok(()),
        }
    }

    /// Deletes the skill `name`: a link goes, its target stays.
    pub fn remove(&self, name: &Name) -> Result<(), Error> {
        let dir = self.path.join(name.as_ref());
        let meta = fs::symlink_metadata(&dir).map_err(|_| Error::NoSkill {
            name: name.clone(),
            folder: self.path.clone(),
        })?;
        if meta.file_type().is_symlink() {
            fs::remove_file(&dir).map_err(io_at(&dir))
        } else {
            fs::remove_dir_all(&dir).map_err(io_at(&dir))
        }
    }
}

pub(crate) fn write(path: &Path, bytes: &[u8]) -> Result<(), Error> {
    static WRITES: AtomicU64 = AtomicU64::new(0);
    let dir = path.parent().unwrap_or(path);
    fs::create_dir_all(dir).map_err(io_at(dir))?;
    let (tmp, mut f) = loop {
        let n = WRITES.fetch_add(1, Ordering::Relaxed);
        let tmp = path.with_extension(format!("tmp{n}"));
        let opened = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(&tmp);
        match opened {
            Ok(f) => break (tmp, f),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {}
            Err(e) => return Err(io_at(&tmp)(e)),
        }
    };
    let done = f
        .write_all(bytes)
        .and_then(|()| f.sync_all())
        .and_then(|()| fs::rename(&tmp, path));
    if done.is_err() {
        fs::remove_file(&tmp).ok();
    }
    done.map_err(io_at(path))
}
