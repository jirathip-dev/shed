use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};

use crate::store::write_private;

static KEEPING: Mutex<()> = Mutex::new(());

/// Which account each proxy key's last call was for, by the store's id, beside the state file.
pub struct Signers {
    file: PathBuf,
}

impl Signers {
    /// The signers beside the state file `state`.
    #[must_use]
    pub fn beside(state: &Path) -> Self {
        Self {
            file: state.with_file_name("proxy-signers.json"),
        }
    }

    fn all(&self) -> BTreeMap<String, String> {
        let text = fs::read_to_string(&self.file).unwrap_or_default();
        serde_json::from_str(&text).unwrap_or_default()
    }

    /// The id of the account that key `key`'s last call was for; none before a call and for an account from before ids.
    #[must_use]
    pub fn of(&self, key: &str) -> Option<String> {
        self.all().remove(key)
    }

    /// Key `key`'s last call was for the account with `id`.
    pub fn signed(&self, key: &str, id: Option<&str>) {
        let _held = KEEPING.lock().unwrap_or_else(PoisonError::into_inner);
        let mut all = self.all();
        if all.get(key).map(String::as_str) == id {
            return;
        }
        match id {
            Some(id) => all.insert(key.to_owned(), id.to_owned()),
            None => all.remove(key),
        };
        if let Ok(json) = serde_json::to_vec(&all) {
            write_private(&self.file, &json).ok();
        }
    }
}
