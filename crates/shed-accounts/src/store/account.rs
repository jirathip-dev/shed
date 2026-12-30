use std::fs;
use std::path::Path;

use shed_proto::flow::{Flow, account::State};
use shed_proto::{Account, AuthError, Drift, Provider, RpcError, Spend, TokenInfo};

use super::{DEFAULT, Store, valid};
use crate::token;

/// The record's `setup_files` and `[login_share]` `deny` that `folder` holds.
#[must_use]
pub fn setup(provider: &Provider, folder: &Path) -> Vec<String> {
    let held = |f: &&String| holds(&provider.setup_ignore, folder, f);
    let deny = provider.login_share.iter().flat_map(|s| &s.deny);
    provider
        .setup_files
        .iter()
        .chain(deny)
        .filter(held)
        .cloned()
        .collect()
}

fn holds(ignore: &[String], folder: &Path, rel: &str) -> bool {
    if ignore.iter().any(|i| i == rel) || fs::symlink_metadata(folder.join(rel)).is_err() {
        return false;
    }
    let under = format!("{rel}/");
    if !ignore.iter().any(|i| i.starts_with(&under)) {
        return true;
    }
    fs::read_dir(folder.join(rel)).map_or(true, |entries| {
        entries.flatten().any(|e| {
            let name = e.file_name();
            holds(
                ignore,
                folder,
                &format!("{under}{}", name.to_string_lossy()),
            )
        })
    })
}

fn works(provider: &Provider, reading: &super::Reading) -> bool {
    let read_at = reading.usage.as_ref().map(|u| u.read_at);
    provider.usage.is_some()
        && reading.signed_in
        && read_at.is_some_and(|t| Some(t) >= reading.checked_at)
}

impl Store {
    pub fn account(&self, provider: &Provider, name: &str) -> Result<Account, RpcError> {
        self.account_at(provider, name, shed_core::clock::unix_now())
    }

    pub(crate) fn account_at(
        &self,
        provider: &Provider,
        name: &str,
        now: u64,
    ) -> Result<Account, RpcError> {
        let key = format!("{}/{name}", provider.agent);
        let reading = self.readings().remove(&key).unwrap_or_default();
        self.account_with(provider, name, now, reading)
    }

    pub(super) fn account_with(
        &self,
        provider: &Provider,
        name: &str,
        now: u64,
        reading: super::Reading,
    ) -> Result<Account, RpcError> {
        let folder = self.folder(provider, name)?;
        let days = provider.token.as_ref().map(|t| t.days);
        let token = token::info(&self.token_file(provider, name), days).map(|t| TokenInfo {
            rejected: reading.rejected == Some(t.saved_at),
            ..t
        });
        let limited_until = (reading.limited_until).filter(|t| *t > now);
        let ends = (reading.ends.as_ref()).and_then(|e| e.shown(token.as_ref(), now));
        let differ =
            (provider.credentials.as_ref()).filter(|_| reading.drift == Some(Drift::Drifted));
        let unauthed =
            (reading.unauthed.as_ref()).filter(|u| !u.cleared(provider, &reading, token.as_ref()));
        let drifted = differ.filter(|_| unauthed.is_some() || !works(provider, &reading));
        let retry_at = (unauthed.and_then(|u| u.retry_at(provider, &reading)))
            .or(reading.unanswered.map(super::Unanswered::retry_at));
        let signed = reading.signed_in || token.is_some_and(|t| !t.rejected);
        let state = if !signed || drifted.is_some() || unauthed.is_some() {
            State::SignedOut
        } else if limited_until.is_some() {
            State::AtLimit
        } else {
            State::SignedIn
        };
        let flow = Some(Flow {
            state,
            since: reading.checked_at.unwrap_or(0),
            row: String::new(),
            stuck: None,
        });
        let failed = unauthed.is_some();
        let status = match (unauthed, limited_until, reading.limit_note.as_deref()) {
            (Some(u), ..) => {
                let (session, at) = (u.session.clone(), u.at);
                AuthError { session, at }.to_string()
            }
            (None, Some(_), Some(note)) if reading.line.is_empty() => format!("resets {note}"),
            (None, Some(_), Some(note)) if !reading.line.contains(note) => {
                format!("{} · resets {note}", reading.line)
            }
            _ => reading.line,
        };
        let line = match (drifted, differ, reading.drift) {
            (Some(record), ..) => crate::check::fix(provider, record, folder.as_deref()),
            (None, Some(record), _) => {
                let note = format!("{} holds another login; the one in use works", record.file);
                let said = [status, note].into_iter().filter(|s| !s.is_empty());
                said.collect::<Vec<_>>().join(" · ")
            }
            (.., Some(Drift::Unknown)) if !failed => {
                "keychain not readable: drift unknown".to_owned()
            }
            _ => status,
        };
        Ok(Account {
            provider: provider.agent.clone(),
            name: name.to_owned(),
            adopted: fs::read_link(self.entry(provider, name)).is_ok(),
            setup: folder
                .as_deref()
                .map(|f| setup(provider, f))
                .unwrap_or_default(),
            folder,
            flow,
            who: reading.who,
            line,
            drift: reading.drift,
            checked_at: reading.checked_at,
            retry_at,
            limited_until,
            usage: reading.usage,
            balance: reading.balance,
            spend: Spend::of_month(reading.spend, reading.fell),
            token,
            runs: 0,
            login: None,
            preferred: reading.preferred,
            ends,
        })
    }

    /// The provider's accounts, `default` first, then by name.
    #[must_use]
    pub fn ls(&self, provider: &Provider) -> Vec<Account> {
        self.ls_at(provider, shed_core::clock::unix_now())
    }

    #[must_use]
    pub(crate) fn ls_at(&self, provider: &Provider, now: u64) -> Vec<Account> {
        let dir = self.root.join(&provider.agent);
        let mut names: Vec<String> = (fs::read_dir(dir).into_iter().flatten().flatten())
            .filter_map(|e| e.file_name().into_string().ok())
            .map(|n| {
                n.strip_suffix(".token")
                    .map_or_else(|| n.clone(), str::to_owned)
            })
            .filter(|n| valid(n) && n != DEFAULT)
            .collect();
        names.sort();
        names.dedup();
        let default = (provider.config_dir_var.is_some()).then(|| DEFAULT.to_owned());
        let names = default.into_iter().chain(names);
        let mut readings = self.readings();
        names
            .filter_map(|n| {
                let key = format!("{}/{n}", provider.agent);
                let reading = readings.remove(&key).unwrap_or_default();
                self.account_with(provider, &n, now, reading).ok()
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use shed_proto::ErrorCode;

    use crate::store::tests::{add, provider, temp};
    use crate::store::{Reading, Store};

    #[test]
    fn a_folder_holding_a_setup_is_refused_account_setup() {
        let dir = temp("store-setup");
        let store = Store::beside(&dir.path().join("state.json"));
        let p = provider();
        let owners = dir.path().join("owners");
        fs::create_dir_all(owners.join("skills")).expect("mkdir");
        let refused = store
            .add(&p, &add("mine", Some(&owners)))
            .expect_err("refused");
        assert_eq!(refused.code, ErrorCode::AccountSetup.code());
        assert!(refused.message.contains("skills"), "{}", refused.message);
        assert!(store.account(&p, "mine").is_err());
        let made = store.add(&p, &add("made", None)).expect("added");
        let folder = made.folder.expect("folder");
        fs::write(folder.join("settings.json"), "{}").expect("write");
        assert_eq!(
            store.account(&p, "made").expect("read").setup,
            ["settings.json"]
        );
    }

    #[test]
    fn what_the_agent_writes_itself_is_no_setup() {
        let dir = temp("store-ignore");
        let store = Store::beside(&dir.path().join("state.json"));
        let mut p = provider();
        p.setup_files = vec!["skills".into(), "plugins".into()];
        p.setup_ignore = ["skills/synced", "plugins/store", "plugins/synced"]
            .map(String::from)
            .to_vec();
        let folder = store.add(&p, &add("made", None)).expect("added").folder;
        let folder = folder.expect("folder");
        for d in ["skills/synced/org/s", "plugins/store", "plugins/synced/b"] {
            fs::create_dir_all(folder.join(d)).expect("mkdir");
        }
        fs::write(folder.join("plugins/store/p.json"), "{}").expect("write");
        let setup = || store.account(&p, "made").expect("read").setup;
        assert!(setup().is_empty(), "{:?}", setup());
        fs::create_dir_all(folder.join("skills/my-skill")).expect("mkdir");
        fs::write(folder.join("skills/my-skill/SKILL.md"), "x").expect("write");
        assert_eq!(setup(), ["skills"]);
        fs::write(folder.join("plugins/installed_plugins.json"), "{}").expect("write");
        assert_eq!(setup(), ["skills", "plugins"]);
    }

    #[test]
    fn a_folder_with_only_agent_written_entries_is_one_auto_picks() {
        let dir = temp("store-usable");
        let store = Store::beside(&dir.path().join("state.json"));
        let mut p = provider();
        p.setup_files = vec!["skills".into(), "plugins".into()];
        p.setup_ignore = [
            "skills/synced",
            "plugins/synced",
            "plugins/store",
            "plugins/.last_inuse_sweep",
        ]
        .map(String::from)
        .to_vec();
        let folder = store.add(&p, &add("jk", None)).expect("added").folder;
        let folder = folder.expect("folder");
        fs::create_dir_all(folder.join("skills/synced/x")).expect("mkdir");
        fs::create_dir_all(folder.join("plugins/store")).expect("mkdir");
        fs::write(folder.join("plugins/store/y.json"), "{}").expect("write");
        let ready = Reading {
            signed_in: true,
            ..store.reading(&p, "jk")
        };
        store.keep(&p, "jk", ready).expect("kept");
        let jk = || store.account(&p, "jk").expect("read");
        assert!(jk().setup.is_empty(), "{:?}", jk().setup);
        assert!(crate::choice::usable(&jk()).is_ok());
        assert_eq!(
            crate::choice::pick(&store.ls(&p), None, 0).expect("picked"),
            "jk"
        );
        fs::create_dir_all(folder.join("skills/mine")).expect("mkdir");
        fs::write(folder.join("skills/mine/SKILL.md"), "x").expect("write");
        assert_eq!(jk().setup, ["skills"]);
        let refused = crate::choice::usable(&jk()).expect_err("refused");
        assert_eq!(refused.code, ErrorCode::AccountSetup.code());
        assert!(crate::choice::pick(&store.ls(&p), None, 0).is_err());
    }
}
