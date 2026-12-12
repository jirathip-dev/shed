mod account;
mod auth;
mod days;
mod ends;
mod reading;
mod spend;

use std::fs::{self, DirBuilder, OpenOptions};
use std::io::Write as _;
use std::os::unix::fs::{DirBuilderExt as _, OpenOptionsExt as _};
use std::path::{Path, PathBuf};

use shed_proto::{Account, AccountAdd, ErrorCode, Provider, RpcError};

pub use account::setup;
pub use auth::Unauthed;
pub use days::Used;
pub use ends::Ends;
pub use reading::Reading;

use crate::token::Token;

/// The name of the CLI's own default folder.
pub const DEFAULT: &str = "default";

const DAY: u64 = 86_400;

/// The accounts folder beside the state file.
pub struct Store {
    root: PathBuf,
}

fn bad(why: impl std::fmt::Display) -> RpcError {
    RpcError::new(ErrorCode::InvalidParams, why)
}

fn io(path: &Path) -> impl Fn(std::io::Error) -> RpcError {
    move |e| RpcError::new(ErrorCode::Io, format!("{}: {e}", path.display()))
}

fn valid(name: &str) -> bool {
    !name.is_empty()
        && (name.bytes()).all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

pub(crate) fn write_private(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let temp = path.with_extension("new");
    let mut file = (OpenOptions::new().write(true).create(true).truncate(true))
        .mode(0o600)
        .open(&temp)?;
    file.write_all(bytes)?;
    file.sync_all()?;
    fs::rename(temp, path)
}

/// The login terminal's name.
#[must_use]
pub fn login_terminal(provider: &str, name: &str) -> String {
    format!("login-{provider}-{name}")
}

impl Store {
    /// The store beside the state file `state`.
    #[must_use]
    pub fn beside(state: &Path) -> Self {
        Self {
            root: state.with_file_name("accounts"),
        }
    }

    fn entry(&self, provider: &Provider, name: &str) -> PathBuf {
        self.root.join(&provider.agent).join(name)
    }

    pub(crate) fn token_file(&self, provider: &Provider, name: &str) -> PathBuf {
        self.root
            .join(&provider.agent)
            .join(format!("{name}.token"))
    }

    fn made(dir: &Path) -> Result<(), RpcError> {
        (DirBuilder::new().recursive(true).mode(0o700))
            .create(dir)
            .map_err(io(dir))
    }

    pub fn folder(&self, provider: &Provider, name: &str) -> Result<Option<PathBuf>, RpcError> {
        let key_only = provider.config_dir_var.is_none();
        if name == DEFAULT && !key_only {
            return Ok(None);
        }
        let entry = if key_only {
            self.token_file(provider, name)
        } else {
            self.entry(provider, name)
        };
        if !valid(name) || fs::symlink_metadata(&entry).is_err() {
            let why = format!("{} has no account {name}", provider.agent);
            return Err(RpcError::new(ErrorCode::NoAccount, why));
        }
        Ok((!key_only).then_some(fs::read_link(&entry).unwrap_or(entry)))
    }

    pub fn add(&self, provider: &Provider, p: &AccountAdd) -> Result<Account, RpcError> {
        if !valid(&p.name) || p.name == DEFAULT {
            return Err(bad("name must match [a-z0-9-]+ and not be default"));
        }
        let key_only = provider.config_dir_var.is_none();
        if key_only && (p.folder.is_some() || p.token_file.is_none()) {
            let why = format!(
                "a {} account is only a key: a token file, no folder",
                provider.agent
            );
            return Err(bad(why));
        }
        let entry = self.entry(provider, &p.name);
        Self::made(entry.parent().unwrap_or(&self.root))?;
        if fs::symlink_metadata(&entry).is_ok() {
            if fs::read_link(&entry).ok() != p.folder {
                let why = format!("{}/{} is another folder", provider.agent, p.name);
                return Err(bad(why));
            }
        } else if let Some(folder) = &p.folder {
            if !folder.is_absolute() || !folder.is_dir() {
                return Err(bad(format!("{} is no folder", folder.display())));
            }
            if let Some(file) = setup(provider, folder).first() {
                let why = format!("{} holds {file}: a setup, not a login", folder.display());
                return Err(RpcError::new(ErrorCode::AccountSetup, why));
            }
            std::os::unix::fs::symlink(folder, &entry).map_err(io(&entry))?;
        } else if !key_only {
            Self::made(&entry)?;
        }
        if let Some(file) = &p.token_file {
            let path = self.token_file(provider, &p.name);
            Token::read(file)?.save(&path).map_err(io(&path))?;
        }
        self.account(provider, &p.name)
    }

    pub fn save_token(
        &self,
        provider: &Provider,
        name: &str,
        token: &Token,
    ) -> Result<(), RpcError> {
        self.folder(provider, name)?;
        let path = self.token_file(provider, name);
        token.save(&path).map_err(io(&path))
    }

    pub fn remove(&self, provider: &Provider, name: &str) -> Result<(), RpcError> {
        if name == DEFAULT {
            return Err(bad(
                "default is the CLI's own folder; shed does not remove it",
            ));
        }
        self.folder(provider, name)?;
        let entry = self.entry(provider, name);
        let gone = if provider.config_dir_var.is_none() {
            Ok(())
        } else if fs::read_link(&entry).is_ok() {
            fs::remove_file(&entry)
        } else {
            fs::remove_dir_all(&entry)
        };
        gone.map_err(io(&entry))?;
        fs::remove_file(self.token_file(provider, name)).ok();
        let key = format!("{}/{name}", provider.agent);
        self.update(|all| {
            all.remove(&key);
        })
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use std::fs;
    use std::os::unix::fs::PermissionsExt as _;
    use std::path::{Path, PathBuf};

    use shed_proto::{AccountAdd, AccountState, ErrorCode, Provider};

    use super::Store;

    pub(crate) struct Temp(PathBuf);

    impl Temp {
        pub(crate) fn path(&self) -> &Path {
            &self.0
        }
    }

    impl Drop for Temp {
        fn drop(&mut self) {
            fs::remove_dir_all(&self.0).ok();
        }
    }

    pub(crate) fn temp(name: &str) -> Temp {
        let pid = shed_core::runner::pid();
        let dir = std::env::temp_dir().join(format!("shed-accounts-{name}-{pid}"));
        fs::remove_dir_all(&dir).ok();
        fs::create_dir_all(&dir).expect("temp dir");
        Temp(dir)
    }

    pub(crate) fn provider() -> Provider {
        Provider {
            agent: "fake".into(),
            config_dir_var: Some("FAKE_HOME".into()),
            setup_files: vec!["settings.json".into(), "skills".into()],
            ..Provider::default()
        }
    }

    pub(crate) fn signed_in(mut all: Vec<shed_proto::Account>) -> Vec<shed_proto::Account> {
        use shed_proto::flow::{Flow, account::State};
        for a in &mut all {
            let state = match a.state {
                AccountState::Ready => State::SignedIn,
                _ => State::SignedOut,
            };
            let row = String::new();
            a.flow = Some(Flow {
                state,
                since: 0,
                row,
                stuck: None,
            });
        }
        all
    }

    pub(crate) fn add(name: &str, folder: Option<&Path>) -> AccountAdd {
        AccountAdd {
            provider: "fake".into(),
            name: name.into(),
            folder: folder.map(Path::to_path_buf),
            token_file: None,
            machine: None,
        }
    }

    #[test]
    fn add_makes_an_empty_private_folder_once() {
        let dir = temp("store-add");
        let store = Store::beside(&dir.path().join("state.json"));
        let p = provider();
        let first = store.add(&p, &add("work", None)).expect("added");
        let again = store.add(&p, &add("work", None)).expect("added twice");
        assert_eq!(first, again);
        let folder = first.folder.expect("a folder");
        assert_eq!(folder, dir.path().join("accounts/fake/work"));
        let mode = fs::metadata(&folder).expect("meta").permissions().mode();
        assert_eq!(mode & 0o777, 0o700);
        assert_eq!(first.state, AccountState::SignedOut);
        let names: Vec<_> = store.ls(&p).into_iter().map(|a| a.name).collect();
        assert_eq!(names, ["default", "work"]);
        assert!(store.add(&p, &add("Work", None)).is_err());
        assert!(store.add(&p, &add("default", None)).is_err());
    }

    #[test]
    fn adopting_a_folder_links_it_and_remove_keeps_it() {
        let dir = temp("store-adopt");
        let store = Store::beside(&dir.path().join("state.json"));
        let p = provider();
        let theirs = dir.path().join("theirs");
        fs::create_dir(&theirs).expect("mkdir");
        fs::write(theirs.join(".credentials.json"), "{}").expect("write");
        let a = store
            .add(&p, &add("cooee", Some(&theirs)))
            .expect("adopted");
        assert!(a.adopted);
        assert_eq!(a.folder.as_deref(), Some(theirs.as_path()));
        store
            .add(&p, &add("cooee", Some(&theirs)))
            .expect("adopted twice");
        assert!(store.add(&p, &add("cooee", None)).is_err());
        store.remove(&p, "cooee").expect("removed");
        assert!(theirs.join(".credentials.json").exists());
        let gone = store.account(&p, "cooee").expect_err("gone");
        assert_eq!(gone.code, ErrorCode::NoAccount.code());
    }
}
