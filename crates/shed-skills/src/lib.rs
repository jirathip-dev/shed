#![forbid(unsafe_code)]

mod fetch;
mod folder;
mod gate;
mod library;
mod lock;
mod name;
mod skill;

use std::io;
use std::path::PathBuf;

pub use fetch::{Fetch, Git};
pub use folder::{Folder, Listing, REPO, Refused};
pub use gate::{Gated, Risk, gate};
pub use library::{BuiltIn, Commit, Library, Pin, Source, Update};
pub use name::Name;
pub use skill::{Entry, Flaw, Limit, Skill};

/// The most skills a folder lists.
pub const MAX: usize = 20;

/// Why a skill call failed; each names the path, folder, name or url it is about.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("{0:?} isn't a skill name: lowercase letters, digits and -")]
    Name(String),
    #[error("{} is in no git repository: name the skill folder with --from", .start.display())]
    NoRepo { start: PathBuf },
    #[error("no skill {name} in {}", .folder.display())]
    NoSkill { name: Name, folder: PathBuf },
    #[error("{}: {why}", .path.display())]
    Flawed { path: PathBuf, why: Flaw },
    #[error("there is a skill {0} already")]
    Taken(Name),
    #[error("a folder keeps at most {MAX} skills")]
    Full,
    #[error("{}: {source}", .path.display())]
    Io { path: PathBuf, source: io::Error },
    #[error("skill index: {0}")]
    Index(String),
    #[error("the skill library has no {0}")]
    NotInLibrary(Name),
    #[error("{url}: {why}")]
    Fetch { url: String, why: String },
    #[error("skill {name} is refused: {at}")]
    Gated { name: Name, at: Gated },
    #[error("{}: {why}", .path.display())]
    Lock { path: PathBuf, why: String },
}
