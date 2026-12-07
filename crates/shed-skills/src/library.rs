use std::fmt;
use std::str::FromStr;

use serde::Deserialize;

use crate::fetch::{self, Fetch};
use crate::lock::{self, Locked, sha256};
use crate::{Error, Folder, Name, Skill, gate};

/// The caller's built-in skills, which a `first_party = true` source reads: (name, `SKILL.md` text).
pub type BuiltIn = &'static [(&'static str, &'static str)];

/// A reviewed commit: 40 hex digits.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Commit(String);

impl FromStr for Commit {
    type Err = Error;

    fn from_str(s: &str) -> Result<Self, Error> {
        if s.len() == 40 && s.bytes().all(|b| b.is_ascii_hexdigit()) {
            Ok(Self(s.to_owned()))
        } else {
            Err(Error::Index(format!("{s:?} isn't a 40-hex commit")))
        }
    }
}

impl AsRef<str> for Commit {
    fn as_ref(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for Commit {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// How a source is pinned.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Pin {
    Commit(Commit),
    BuiltIn,
}

/// One source of the library: a git repo holding `skills/<name>/SKILL.md`, or the built-in set.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Source {
    /// Its git url.
    pub url: String,
    /// What it is pinned to.
    pub pin: Pin,
    /// The skills it holds.
    pub skills: Vec<Name>,
}

/// `skills.toml`, parsed and checked: every git source is pinned.
#[derive(Debug, Clone)]
pub struct Library {
    sources: Vec<Source>,
    built_in: BuiltIn,
}

/// What an update did to one library skill.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Update {
    Current,
    Updated,
    Kept { new: Skill, old: String },
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct IndexFile {
    #[serde(default)]
    source: Vec<RawSource>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawSource {
    url: String,
    #[serde(default)]
    commit: String,
    #[serde(default)]
    first_party: bool,
    skills: Vec<Name>,
}

impl RawSource {
    fn checked(self) -> Result<Source, Error> {
        if self.url.starts_with('-') {
            return Err(Error::Index(format!("{} isn't a url", self.url)));
        }
        let pin = if self.first_party {
            Pin::BuiltIn
        } else {
            Pin::Commit(self.commit.parse().map_err(|_| {
                Error::Index(format!("{} isn't pinned to a reviewed commit", self.url))
            })?)
        };
        Ok(Source {
            url: self.url,
            pin,
            skills: self.skills,
        })
    }
}

fn commit(pin: &Pin) -> String {
    match pin {
        Pin::Commit(c) => c.to_string(),
        Pin::BuiltIn => String::new(),
    }
}

impl Library {
    /// The index's text, with the caller's built-in set.
    pub fn parse(toml: &str, built_in: BuiltIn) -> Result<Self, Error> {
        let file: IndexFile = toml::from_str(toml).map_err(|e| Error::Index(e.to_string()))?;
        let sources = file.source.into_iter().map(RawSource::checked);
        Ok(Self {
            sources: sources.collect::<Result<_, _>>()?,
            built_in,
        })
    }

    /// Its sources, in the index's order.
    #[must_use]
    pub fn sources(&self) -> &[Source] {
        &self.sources
    }

    fn text(&self, src: &Source, name: &Name, fetch: &Fetch<'_>) -> Result<String, Error> {
        match &src.pin {
            Pin::Commit(c) => fetch::pinned(fetch, &src.url, c, name),
            Pin::BuiltIn => self
                .built_in
                .iter()
                .find(|(n, _)| *n == name.as_ref())
                .map(|(_, t)| (*t).to_owned())
                .ok_or_else(|| Error::Fetch {
                    url: src.url.clone(),
                    why: format!("the built-in set has no skill {name}"),
                }),
        }
    }

    fn gated(src: &Source, name: &Name, text: &str, folder: &Folder) -> Result<Skill, Error> {
        gate(text).map_err(|at| Error::Gated {
            name: name.clone(),
            at,
        })?;
        Skill::parse(name.clone(), text, folder.limit()).map_err(|why| Error::Fetch {
            url: src.url.clone(),
            why: format!("skills/{name}/SKILL.md: {why}"),
        })
    }

    /// Adds the library's skill `name` to `folder`, fetched at its source's pin, and records it in the folder's lock.
    pub fn add(&self, folder: &Folder, name: &Name, fetch: &Fetch<'_>) -> Result<Skill, Error> {
        let src = self
            .sources
            .iter()
            .find(|s| s.skills.contains(name))
            .ok_or_else(|| Error::NotInLibrary(name.clone()))?;
        let text = self.text(src, name, fetch)?;
        let skill = Self::gated(src, name, &text, folder)?;
        folder.save(&skill, None)?;
        let mut all = lock::read(folder)?;
        all.retain(|l| l.name != *name);
        all.push(Locked {
            name: name.clone(),
            url: src.url.clone(),
            commit: commit(&src.pin),
            from: sha256(&text),
            saved: sha256(&skill.file()),
        });
        lock::write(folder, &all)?;
        Ok(skill)
    }

    /// Brings the folder's library skills up to the index: a clean one is replaced, an edited one kept for the owner; one the owner deleted is forgotten.
    pub fn update(&self, folder: &Folder, fetch: &Fetch<'_>) -> Result<Vec<(Name, Update)>, Error> {
        let mut out = Vec::new();
        let mut kept = Vec::new();
        for mut l in lock::read(folder)? {
            let mine = match folder.read(&l.name) {
                Ok(s) => Some(s.file()),
                Err(Error::NoSkill { .. }) => continue,
                Err(Error::Flawed { .. }) => None,
                Err(e) => return Err(e),
            };
            let src = self
                .sources
                .iter()
                .find(|s| s.url == l.url && s.skills.contains(&l.name));
            let Some(src) = src else {
                kept.push(l);
                continue;
            };
            let text = self.text(src, &l.name, fetch)?;
            let from = sha256(&text);
            let done = if from == l.from {
                Update::Current
            } else {
                let new = Self::gated(src, &l.name, &text, folder)?;
                let file = new.file();
                let clean = mine.is_some_and(|m| sha256(&m) == l.saved || m == file);
                (l.from, l.commit, l.saved) = (from, commit(&src.pin), sha256(&file));
                if clean {
                    folder.save(&new, Some(&l.name))?;
                    Update::Updated
                } else {
                    let old = folder.check(&new, Some(&l.name))?;
                    Update::Kept { new, old }
                }
            };
            out.push((l.name.clone(), done));
            kept.push(l);
        }
        lock::write(folder, &kept)?;
        Ok(out)
    }
}
