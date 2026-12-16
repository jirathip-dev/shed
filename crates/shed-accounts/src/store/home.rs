use std::fs;
use std::path::{Path, PathBuf};

use shed_proto::{LoginShare, Provider, RpcError};

use super::{DEFAULT, Store, io};

/// The record's `default_folder`, `~/` resolved against `home`.
#[must_use]
pub fn owners(provider: &Provider, home: &Path) -> Option<PathBuf> {
    let dir = provider.default_folder.as_deref()?;
    Some(
        dir.strip_prefix("~/")
            .map_or_else(|| dir.into(), |rest| home.join(rest)),
    )
}

fn denying(provider: &Provider) -> Option<&LoginShare> {
    (provider.login_share.as_ref()).filter(|s| !s.deny.is_empty())
}

fn link(from: &Path, at: &Path) -> Result<(), RpcError> {
    if fs::read_link(at).is_ok_and(|to| to == from) {
        return Ok(());
    }
    if let Some(parent) = at.parent() {
        Store::made(parent)?;
    }
    fs::remove_file(at).ok();
    std::os::unix::fs::symlink(from, at).map_err(io(at))
}

fn keep_out(at: &Path) -> Result<(), RpcError> {
    let gone = match fs::symlink_metadata(at) {
        Err(_) => return Ok(()),
        Ok(m) if m.is_dir() => fs::remove_dir_all(at),
        Ok(_) => fs::remove_file(at),
    };
    gone.map_err(io(at))
}

impl Store {
    /// The shed-owned folder `default` runs on when the record's `[login_share]` has `deny`.
    #[must_use]
    pub fn default_home(&self, provider: &Provider) -> Option<PathBuf> {
        denying(provider).map(|_| self.entry(provider, DEFAULT))
    }

    /// The folder a run on `name` gets in `config_dir_var` (none: the CLI's), the shed-owned default made ready.
    pub fn home(
        &self,
        provider: &Provider,
        name: &str,
        home: &Path,
    ) -> Result<Option<PathBuf>, RpcError> {
        let (Some(share), DEFAULT) = (denying(provider), name) else {
            return self.folder(provider, name);
        };
        let dir = self.entry(provider, DEFAULT);
        Self::made(&dir)?;
        if let Some(owners) = owners(provider, home) {
            for rel in &share.link {
                link(&owners.join(rel), &dir.join(rel))?;
            }
        }
        for rel in &share.deny {
            keep_out(&dir.join(rel))?;
        }
        Ok(Some(dir))
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;
    use std::fs;
    use std::path::{Path, PathBuf};

    use shed_proto::flow::account::State;
    use shed_proto::{ErrorCode, LoginShare, Provider};

    use crate::check::status;
    use crate::env::Injected;
    use crate::store::Store;
    use crate::store::tests::{add, provider, temp};

    const INSTRUCTIONS: [&str; 2] = ["AGENTS.md", "AGENTS.override.md"];

    fn denying() -> Provider {
        Provider {
            default_folder: Some("~/.fake".into()),
            login_share: Some(LoginShare {
                link: vec!["auth.json".into()],
                deny: INSTRUCTIONS.map(String::from).to_vec(),
                ..LoginShare::default()
            }),
            ..provider()
        }
    }

    fn run_home(store: &Store, p: &Provider, name: &str, home: &Path) -> PathBuf {
        let run = Injected::for_run(store, p, name, &BTreeMap::new(), home).expect("injected");
        assert!(
            !run.unset.iter().any(|v| v == "FAKE_HOME"),
            "{:?}",
            run.unset
        );
        PathBuf::from(run.set.get("FAKE_HOME").expect("FAKE_HOME set"))
    }

    fn names(dir: &Path) -> Vec<String> {
        let entries = fs::read_dir(dir).expect("read the home").flatten();
        let mut all: Vec<_> = entries
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .collect();
        all.sort();
        all
    }

    #[test]
    fn a_default_run_gets_a_shed_owned_home_with_only_the_linked_sign_in() {
        let dir = temp("home-default");
        let store = Store::beside(&dir.path().join("state.json"));
        let p = denying();
        let owners = dir.path().join(".fake");
        fs::create_dir_all(owners.join("memories")).expect("mkdir");
        fs::create_dir_all(owners.join("skills/mine")).expect("mkdir");
        for file in ["auth.json", "config.toml"].iter().chain(&INSTRUCTIONS) {
            fs::write(owners.join(file), "owner's").expect("write");
        }
        let ours = dir.path().join("accounts/fake/default");
        fs::create_dir_all(&ours).expect("mkdir");
        for file in INSTRUCTIONS {
            fs::write(ours.join(file), "left").expect("write");
        }
        let home = run_home(&store, &p, "default", dir.path());
        assert_eq!(home, ours);
        assert_eq!(names(&home), ["auth.json"]);
        let auth = home.join("auth.json");
        assert_eq!(
            fs::read_link(&auth).expect("a link"),
            owners.join("auth.json")
        );
        fs::write(owners.join("auth.json"), "refreshed").expect("write");
        assert_eq!(fs::read_to_string(&auth).expect("read"), "refreshed");
        fs::write(home.join("AGENTS.md"), "written").expect("write");
        fs::create_dir(home.join("AGENTS.override.md")).expect("mkdir");
        fs::write(home.join("sessions"), "the agent's").expect("write");
        assert_eq!(run_home(&store, &p, "default", dir.path()), ours);
        assert_eq!(names(&home), ["auth.json", "sessions"]);
        assert_eq!(
            fs::read_to_string(owners.join("AGENTS.md")).expect("kept"),
            "owner's"
        );
    }

    #[test]
    fn a_named_run_never_starts_on_a_home_that_holds_an_instruction_file() {
        let dir = temp("home-named");
        let store = Store::beside(&dir.path().join("state.json"));
        let p = denying();
        let folder = store.add(&p, &add("work", None)).expect("added").folder;
        let folder = folder.expect("a folder");
        fs::write(folder.join("auth.json"), "{}").expect("write");
        assert_eq!(run_home(&store, &p, "work", dir.path()), folder);
        for file in INSTRUCTIONS {
            fs::write(folder.join(file), "x").expect("write");
            let refused = Injected::for_run(&store, &p, "work", &BTreeMap::new(), dir.path());
            let refused = refused.map(|_| ()).expect_err("refused");
            assert_eq!(refused.code, ErrorCode::AccountSetup.code(), "{file}");
            assert!(refused.message.contains(file), "{}", refused.message);
            fs::remove_file(folder.join(file)).expect("rm");
        }
        assert_eq!(
            names(&run_home(&store, &p, "work", dir.path())),
            ["auth.json"]
        );
        let theirs = dir.path().join("theirs");
        fs::create_dir(&theirs).expect("mkdir");
        fs::write(theirs.join("AGENTS.md"), "x").expect("write");
        let refused = store
            .add(&p, &add("theirs", Some(&theirs)))
            .expect_err("refused");
        assert_eq!(refused.code, ErrorCode::AccountSetup.code());
    }

    #[tokio::test]
    async fn default_stays_one_signed_in_account_checked_on_the_cli_s_own_folder() {
        let dir = temp("home-ls");
        let store = Store::beside(&dir.path().join("state.json"));
        let mut p = denying();
        p.status = Some("test -z \"$FAKE_HOME\" && echo in".into());
        run_home(&store, &p, "default", dir.path());
        let read = status(&store, &p, "default", dir.path())
            .await
            .expect("status");
        assert_eq!(read.flow.map(|f| f.state), Some(State::SignedIn));
        let all = store.ls(&p);
        let listed: Vec<_> = all
            .iter()
            .map(|a| (a.name.as_str(), a.flow.as_ref().map(|f| f.state)))
            .collect();
        assert_eq!(listed, [("default", Some(State::SignedIn))]);
    }
}
