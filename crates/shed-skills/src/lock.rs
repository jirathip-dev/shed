use std::fmt::Write as _;
use std::fs;
use std::io;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};
use sha2::{Digest as _, Sha256};

use crate::{Error, Folder, Name};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Locked {
    pub name: Name,
    pub url: String,
    pub commit: String,
    pub from: String,
    pub saved: String,
}

pub(crate) fn sha256(text: &str) -> String {
    Sha256::digest(text.as_bytes())
        .iter()
        .fold(String::new(), |mut s, b| {
            write!(s, "{b:02x}").ok();
            s
        })
}

fn path(folder: &Folder) -> PathBuf {
    let mut p = folder.path().as_os_str().to_owned();
    p.push(".lock");
    PathBuf::from(p)
}

pub(crate) fn read(folder: &Folder) -> Result<Vec<Locked>, Error> {
    let path = path(folder);
    match fs::read(&path) {
        Ok(b) => serde_json::from_slice(&b).map_err(|e| Error::Lock {
            path,
            why: e.to_string(),
        }),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(Vec::new()),
        Err(source) => Err(Error::Io { path, source }),
    }
}

pub(crate) fn write(folder: &Folder, lock: &[Locked]) -> Result<(), Error> {
    let path = path(folder);
    let text = serde_json::to_string_pretty(lock).map_err(|e| Error::Lock {
        path: path.clone(),
        why: e.to_string(),
    })? + "\n";
    crate::folder::write(&path, text.as_bytes())
}
