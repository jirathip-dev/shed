mod account;
mod auth;
mod days;
mod ends;
mod home;
mod keep;
mod marks;
mod order;
mod reading;
mod reject;
mod remove;
mod spend;
mod step;

use std::fs::{self, DirBuilder, OpenOptions};
use std::io::Write as _;
use std::os::unix::fs::{DirBuilderExt as _, OpenOptionsExt as _};
use std::path::{Path, PathBuf};

use shed_proto::{Account, AccountAdd, ErrorCode, Provider, RpcError};

pub use account::setup;
pub use auth::{SLOWEST, Unanswered, Unauthed};
pub use days::Used;
pub use ends::Ends;
pub use home::owners;
pub(crate) use keep::Began;
pub use marks::Saw;
pub use order::LastLimit;
pub use reading::Reading;
pub(crate) use reject::{Opened, Setup};
pub use step::{Asked, Check, Fact, Said};

use crate::keys::random_hex;
use crate::token::Token;
use reading::{Held, hold};
use remove::Aside;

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

fn key_of(provider: &Provider, name: &str) -> String {
    format!("{}/{name}", provider.agent)
}

pub(crate) fn replaced(provider: &Provider, name: &str) -> RpcError {
    let why = format!("{} was removed or replaced", key_of(provider, name));
    RpcError::new(ErrorCode::NoAccount, why)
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
    shed_core::host::settle(&file)?;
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
        let token = p.token_file.as_deref().map(Token::read).transpose()?;
        let held = hold();
        let entry = self.entry(provider, &p.name);
        if !key_only && fs::symlink_metadata(&entry).is_ok() {
            if fs::read_link(&entry).ok() != p.folder {
                let named = key_of(provider, &p.name);
                return Err(bad(format!("{named} is another folder")));
            }
        } else if let Some(folder) = &p.folder {
            if !folder.is_absolute() || !folder.is_dir() {
                return Err(bad(format!("{} is no folder", folder.display())));
            }
            if let Some(file) = setup(provider, folder).first() {
                let why = format!("{} holds {file}: a setup, not a login", folder.display());
                return Err(RpcError::new(ErrorCode::AccountSetup, why));
            }
        }
        if self.folder(provider, &p.name).is_ok() {
            self.make(&held, provider, p, token.as_ref())?;
            return self.account(provider, &p.name);
        }
        let first = Reading {
            id: Some(random_hex(8)?),
            ..Reading::default()
        };
        let orphan = self.token_file(provider, &p.name);
        if orphan.is_dir() {
            return Err(bad(format!("{} is no token file", orphan.display())));
        }
        let orphan = Aside::of(&[orphan])?;
        let named = self.write(&held, |all| {
            all.insert(key_of(provider, &p.name), first);
        });
        if let Err(why) = named {
            return Err(orphan.back(why));
        }
        if let Err(why) = self.make(&held, provider, p, token.as_ref()) {
            self.unmake(&held, provider, &p.name);
            return Err(orphan.back(why));
        }
        orphan.discard();
        self.account(provider, &p.name)
    }

    fn unmake(&self, held: &Held, provider: &Provider, name: &str) {
        fs::remove_file(self.token_file(provider, name)).ok();
        if provider.config_dir_var.is_some() {
            let entry = self.entry(provider, name);
            (fs::remove_file(&entry).or_else(|_| fs::remove_dir(&entry))).ok();
        }
        if self.folder(provider, name).is_err() {
            let left = self.write(held, |all| {
                all.remove(&key_of(provider, name));
            });
            left.ok();
        }
    }

    fn make(
        &self,
        held: &Held,
        provider: &Provider,
        p: &AccountAdd,
        token: Option<&Token>,
    ) -> Result<(), RpcError> {
        let entry = self.entry(provider, &p.name);
        Self::made(entry.parent().unwrap_or(&self.root))?;
        if fs::symlink_metadata(&entry).is_err() {
            if let Some(folder) = &p.folder {
                std::os::unix::fs::symlink(folder, &entry).map_err(io(&entry))?;
            } else if provider.config_dir_var.is_some() {
                Self::made(&entry)?;
            }
        }
        token.map_or(Ok(()), |t| self.put(held, provider, &p.name, t))
    }

    fn put(
        &self,
        held: &Held,
        provider: &Provider,
        name: &str,
        token: &Token,
    ) -> Result<(), RpcError> {
        let path = self.token_file(provider, name);
        let key = key_of(provider, name);
        let same = self.holds(provider, name, token);
        let mut was = None;
        self.write(held, |all| {
            if let Some(reading) = all.get_mut(&key) {
                was = Some(reading.clone());
                let paid = !same && provider.balance.is_some();
                reading.learn(provider, Fact::Keyed { paid });
            }
        })?;
        token.save(&path).map_err(|why| {
            if let Some(was) = was {
                let back = self.write(held, |all| {
                    all.insert(key, was);
                });
                back.ok();
            }
            io(&path)(why)
        })
    }

    /// Saves `token` in the account with `id`; refused when that one is gone or replaced.
    pub fn save_token(
        &self,
        provider: &Provider,
        name: &str,
        id: Option<&str>,
        token: &Token,
    ) -> Result<(), RpcError> {
        let held = hold();
        if !self.is_still(&self.saved()?, provider, name, id) {
            return Err(replaced(provider, name));
        }
        self.put(&held, provider, name, token)
    }
}

#[cfg(test)]
mod props;
#[cfg(test)]
mod step_props;

#[cfg(test)]
pub(crate) mod tests {
    use std::fs;
    use std::os::unix::fs::PermissionsExt as _;
    use std::path::{Path, PathBuf};

    use shed_proto::flow::account::State;
    use shed_proto::{AccountAdd, ErrorCode, Provider, RpcError, UsageProbe, WindowRead};

    use super::{Check, Fact, Said, Store};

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

    pub(crate) fn probe(command: &str) -> UsageProbe {
        UsageProbe {
            command: command.into(),
            env: std::collections::BTreeMap::new(),
            unset: Vec::new(),
            fresh: 300,
            hold: 3600,
            windows: vec![WindowRead {
                id: "5h".into(),
                line: "Session:".into(),
                used: "% used".into(),
                resets: "resets ".into(),
            }],
            extra: None,
        }
    }

    pub(crate) fn ready(began: u64) -> Fact {
        let said = Said {
            signed_in: true,
            line: "in".into(),
            ..Said::default()
        };
        Fact::Checked(Check {
            began,
            status: Some(Ok(said)),
            ..Check::default()
        })
    }

    pub(crate) fn limited(until: u64) -> Fact {
        Fact::Limited {
            at: 0,
            until,
            guess: false,
            note: None,
            usage: None,
        }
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
        assert_eq!(first.flow.map(|f| f.state), Some(State::SignedOut));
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
        remove(&store, &p, "cooee").expect("removed");
        assert!(theirs.join(".credentials.json").exists());
        let gone = store.account(&p, "cooee").expect_err("gone");
        assert_eq!(gone.code, ErrorCode::NoAccount.code());
    }

    pub(crate) fn remove(
        store: &Store,
        p: &Provider,
        name: &str,
    ) -> Result<Vec<PathBuf>, RpcError> {
        let id = store.reading(p, name).id;
        store.remove(p, name, id.as_deref())
    }

    fn blank(store: &Store, p: &Provider, state: State) {
        let read = store.reading(p, "a");
        assert!(read.id.is_some(), "it has no id");
        assert!(!read.signed_in, "an older login signed it in");
        assert_eq!((read.who, read.checked_at), (None, None));
        let now = store.account(p, "a").expect("a").flow.map(|f| f.state);
        assert_eq!(now, Some(state));
    }

    fn key_file(dir: &Path, text: &str) -> PathBuf {
        let file = dir.join("key");
        fs::write(&file, text).expect("key");
        fs::set_permissions(&file, fs::Permissions::from_mode(0o600)).expect("chmod");
        file
    }

    #[test]
    fn an_add_that_failed_leaves_nothing_and_its_retry_starts_blank() {
        let folder = provider();
        let key = Provider {
            config_dir_var: None,
            ..provider()
        };
        for (p, state) in [(folder, State::SignedOut), (key, State::SignedIn)] {
            let dir = temp("store-add-failed");
            let store = Store::beside(&dir.path().join("state.json"));
            let root = dir.path().join("accounts");
            let asked = |text| AccountAdd {
                token_file: (p.config_dir_var.is_none()).then(|| key_file(dir.path(), text)),
                ..add("a", None)
            };
            fs::create_dir_all(root.join("accounts.new")).expect("a write that fails");
            let left = r#"{"fake/a":{"signed_in":true,"who":"old","line":"in","checked_at":1,"usage":null}}"#;
            fs::write(root.join("accounts.json"), left).expect("an older shed's leftover");
            store.add(&p, &asked("k")).expect_err("no reading saved");
            assert!(store.account(&p, "a").is_err(), "a half-made account");
            fs::remove_dir(root.join("accounts.new")).expect("rmdir");
            store.add(&p, &asked("k")).expect("the retry");
            blank(&store, &p, state);
        }
    }

    #[test]
    fn a_token_that_is_not_taken_adds_no_account_and_no_reading() {
        let dir = temp("store-add-token");
        let store = Store::beside(&dir.path().join("state.json"));
        let root = dir.path().join("accounts");
        let key = Provider {
            config_dir_var: None,
            ..provider()
        };
        let asked = |text| AccountAdd {
            token_file: Some(key_file(dir.path(), text)),
            ..add("a", None)
        };
        for p in [provider(), key] {
            store.add(&p, &asked(" ")).expect_err("an empty key");
            assert!(store.account(&p, "a").is_err());
            assert!(!store.readings().contains_key("fake/a"), "an orphan");
            fs::create_dir_all(root.join("fake/a.new")).expect("a write that fails");
            store.add(&p, &asked("k")).expect_err("no token saved");
            assert!(store.account(&p, "a").is_err(), "a half-made account");
            assert!(!store.readings().contains_key("fake/a"), "an orphan");
            fs::remove_dir(root.join("fake/a.new")).expect("rmdir");
            store.add(&p, &asked("k")).expect("the retry");
            blank(&store, &p, State::SignedIn);
            remove(&store, &p, "a").expect("removed");
        }
    }

    #[test]
    fn an_account_whose_token_cannot_be_removed_stays() {
        let dir = temp("store-rm-token");
        let store = Store::beside(&dir.path().join("state.json"));
        let p = provider();
        store.add(&p, &add("a", None)).expect("added");
        let id = store.reading(&p, "a").id;
        let token = store.token_file(&p, "a");
        fs::create_dir(&token).expect("a file that cannot be removed");
        remove(&store, &p, "a").expect_err("the token stays");
        assert!(store.account(&p, "a").is_ok());
        assert_eq!(store.reading(&p, "a").id, id);
        fs::remove_dir(&token).expect("rmdir");
        remove(&store, &p, "a").expect("removed");
        assert!(store.account(&p, "a").is_err());
    }

    fn mode(path: &Path, mode: u32) {
        fs::set_permissions(path, fs::Permissions::from_mode(mode)).expect("chmod");
    }

    #[test]
    fn a_removal_that_is_undone_keeps_every_file_and_one_that_is_done_leaves_none() {
        let dir = temp("store-rm-folder");
        let store = Store::beside(&dir.path().join("state.json"));
        let p = provider();
        let asked = AccountAdd {
            token_file: Some(key_file(dir.path(), "k")),
            ..add("a", None)
        };
        let folder = store.add(&p, &asked).expect("added").folder;
        let folder = folder.expect("a folder");
        let locked = folder.join("m-locked");
        fs::create_dir(&locked).expect("mkdir");
        fs::write(locked.join("file"), "").expect("write");
        for n in 0..50 {
            fs::write(folder.join(format!("{n}")), "").expect("write");
        }
        mode(&locked, 0o500);
        let before = store.account(&p, "a").expect("a");
        let (root, agent) = (
            dir.path().join("accounts"),
            dir.path().join("accounts/fake"),
        );
        let whole = |why: &str| {
            assert_eq!(store.account(&p, "a").expect("it stays"), before, "{why}");
            let files = fs::read_dir(&folder).expect("ls").count();
            assert_eq!((files, locked.join("file").exists()), (51, true), "{why}");
            let token = fs::read_to_string(store.token_file(&p, "a"));
            assert_eq!(token.expect("its token"), "k", "{why}");
        };
        mode(&agent, 0o500);
        let refused = remove(&store, &p, "a");
        mode(&agent, 0o700);
        refused.expect_err("nothing can be moved");
        whole("not moved");
        fs::create_dir(root.join("accounts.new")).expect("a write that fails");
        remove(&store, &p, "a").expect_err("the reading stays");
        fs::remove_dir(root.join("accounts.new")).expect("rmdir");
        whole("moved back");
        let left = remove(&store, &p, "a").expect("removed");
        assert!(left.is_empty(), "{left:?}");
        assert_eq!(fs::read_dir(&agent).expect("ls").count(), 0);
    }

    #[test]
    fn a_sweep_deletes_what_a_removal_left_and_nothing_that_may_go_back() {
        let dir = temp("store-sweep");
        let store = Store::beside(&dir.path().join("state.json"));
        let p = provider();
        store.add(&p, &add("a", None)).expect("added");
        let agent = dir.path().join("accounts/fake");
        let by = "0123456789abcdef";
        let made = |left: &str| {
            fs::create_dir(agent.join(left)).expect("mkdir");
            fs::write(agent.join(left).join("login"), "in").expect("write");
        };
        let (gone, going) = (format!("b.{by}.gone"), format!("b.{by}.going"));
        let (link, token) = (format!("c.{by}.gone"), format!("b.token.{by}.gone"));
        made(&gone);
        made(&going);
        fs::write(agent.join(&token), "k").expect("write");
        let theirs = dir.path().join("theirs");
        fs::create_dir(&theirs).expect("mkdir");
        fs::write(theirs.join("login"), "in").expect("write");
        std::os::unix::fs::symlink(&theirs, agent.join(&link)).expect("link");
        store.add(&p, &add("d", Some(&theirs))).expect("adopted");
        store.sweep(&p);
        for left in [&gone, &link, &token] {
            let left = fs::symlink_metadata(agent.join(left));
            assert!(left.is_err(), "{left:?} is left");
        }
        assert!(agent.join(going).join("login").exists());
        assert!(theirs.join("login").exists(), "it went through a link");
        assert!(store.account(&p, "a").is_ok());
    }

    #[test]
    fn a_sweep_keeps_every_folder_no_removal_left() {
        let dir = temp("store-sweep-theirs");
        let store = Store::beside(&dir.path().join("state.json"));
        let p = provider();
        store.add(&p, &add("a", None)).expect("added");
        let agent = dir.path().join("accounts/fake");
        let theirs = [
            "previous.gone",
            "b.1f.gone",
            "b.0123456789ABCDEF.gone",
            "C_d.0123456789abcdef.gone",
            "b.old.0123456789abcdef.gone",
            "b.token.0123456789abcdef.gone",
        ];
        for name in theirs {
            fs::create_dir(agent.join(name)).expect("mkdir");
            fs::write(agent.join(name).join("login"), "in").expect("write");
        }
        let work = agent.join("previous.gone");
        store.add(&p, &add("work", Some(&work))).expect("adopted");
        store.sweep(&p);
        for name in theirs {
            assert!(agent.join(name).join("login").exists(), "{name}");
        }
        let folder = store.account(&p, "work").expect("work").folder;
        assert!(folder.expect("a folder").join("login").exists());
    }

    #[test]
    fn a_sweep_keeps_what_a_removal_left_while_an_account_of_any_provider_has_adopted_it() {
        let dir = temp("store-sweep-adopted");
        let store = Store::beside(&dir.path().join("state.json"));
        let p = provider();
        let other = Provider {
            agent: "other".into(),
            ..provider()
        };
        let left = dir.path().join("accounts/fake/b.0123456789abcdef.gone");
        for (by, inner) in [(&p, ""), (&other, ""), (&other, "inner")] {
            let folder = left.join(inner);
            fs::create_dir_all(&folder).expect("mkdir");
            fs::write(folder.join("login"), "in").expect("write");
            let to = dir.path().join("elsewhere");
            std::os::unix::fs::symlink(&folder, &to).expect("link");
            store.add(by, &add("work", Some(&to))).expect("adopted");
            store.sweep(&p);
            assert!(to.join("login").exists(), "{} {inner}", by.agent);
            remove(&store, by, "work").expect("removed");
            assert!(to.join("login").exists(), "a removal took it");
            store.sweep(&p);
            assert!(!left.exists(), "nothing holds it any more");
            fs::remove_file(&to).expect("unlink");
        }
    }

    #[test]
    fn a_folder_of_a_key_only_account_s_name_is_not_its_own() {
        let dir = temp("store-key-folder");
        let store = Store::beside(&dir.path().join("state.json"));
        let p = Provider {
            config_dir_var: None,
            ..provider()
        };
        let asked = AccountAdd {
            token_file: Some(key_file(dir.path(), "k")),
            ..add("a", None)
        };
        let agent = dir.path().join("accounts/fake");
        fs::create_dir_all(agent.join("a")).expect("mkdir");
        fs::write(agent.join("a/login"), "in").expect("write");
        fs::create_dir(agent.join("a.new")).expect("a write that fails");
        store.add(&p, &asked).expect_err("no token saved");
        assert!(agent.join("a/login").exists(), "a failed add took it");
        fs::remove_dir(agent.join("a.new")).expect("rmdir");
        store.add(&p, &asked).expect("the retry");
        remove(&store, &p, "a").expect("removed");
        assert!(agent.join("a/login").exists(), "a removal took it");
    }

    #[test]
    fn a_token_left_without_its_account_is_no_later_account_s() {
        let dir = temp("store-orphan");
        let store = Store::beside(&dir.path().join("state.json"));
        let p = provider();
        let agent = dir.path().join("accounts/fake");
        fs::create_dir_all(agent.join("a.new")).expect("a write that fails");
        let orphan = store.token_file(&p, "a");
        fs::write(&orphan, "old").expect("write");
        let asked = AccountAdd {
            token_file: Some(key_file(dir.path(), "k")),
            ..add("a", None)
        };
        store.add(&p, &asked).expect_err("no token saved");
        assert_eq!(fs::read_to_string(&orphan).expect("back"), "old");
        fs::remove_dir(agent.join("a.new")).expect("rmdir");
        let added = store.add(&p, &add("a", None)).expect("added");
        assert_eq!(added.token, None, "it took the old one's token");
        blank(&store, &p, State::SignedOut);
        assert_eq!(fs::read_dir(&agent).expect("ls").count(), 1);
    }

    #[test]
    fn an_account_whose_reading_cannot_be_removed_keeps_its_folder_and_token() {
        let dir = temp("store-rm-reading");
        let store = Store::beside(&dir.path().join("state.json"));
        let theirs = dir.path().join("theirs");
        fs::create_dir(&theirs).expect("mkdir");
        let folder = provider();
        let key = Provider {
            config_dir_var: None,
            ..provider()
        };
        for (p, adopted) in [
            (&folder, None),
            (&folder, Some(theirs.as_path())),
            (&key, None),
        ] {
            let asked = AccountAdd {
                token_file: Some(key_file(dir.path(), "k")),
                ..add("a", adopted)
            };
            let home = store.add(p, &asked).expect("added").folder;
            if let Some(home) = &home {
                fs::write(home.join("login"), "in").expect("login");
            }
            let before = store.account(p, "a").expect("a");
            let id = store.reading(p, "a").id;
            let blocked = dir.path().join("accounts/accounts.new");
            fs::create_dir(&blocked).expect("a write that fails");
            remove(&store, p, "a").expect_err("the reading stays");
            fs::remove_dir(&blocked).expect("rmdir");
            assert_eq!(store.account(p, "a").expect("it stays"), before);
            assert_eq!(store.reading(p, "a").id, id);
            let token = fs::read_to_string(store.token_file(p, "a"));
            assert_eq!(token.expect("its token"), "k");
            assert!(home.is_none_or(|h| h.join("login").exists()), "its login");
            remove(&store, p, "a").expect("removed");
            let left = fs::read_dir(dir.path().join("accounts/fake")).expect("ls");
            assert_eq!(left.count(), 0, "something of it is left");
        }
        assert!(theirs.join("login").exists(), "an adopted folder stays");
    }

    #[test]
    fn a_removal_that_outlived_its_account_leaves_the_next_one_of_that_name() {
        let dir = temp("store-rm-late");
        let store = Store::beside(&dir.path().join("state.json"));
        let p = provider();
        store.add(&p, &add("a", None)).expect("added");
        let first = store.reading(&p, "a").id;
        remove(&store, &p, "a").expect("removed");
        store.add(&p, &add("a", None)).expect("added again");
        let next = store.reading(&p, "a").id;
        for stale in [first.as_deref(), None] {
            let refused = store.remove(&p, "a", stale).expect_err("another account");
            assert_eq!(refused.code, ErrorCode::NoAccount.code());
        }
        assert!(store.account(&p, "a").is_ok());
        assert_eq!(store.reading(&p, "a").id, next);
    }
}
