use std::fmt::Write as _;
use std::fs;
use std::io::Read as _;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};

use serde::{Deserialize, Serialize};
use sha2::{Digest as _, Sha256};
use shed_proto::flow::{Flow, key::State};
use shed_proto::{ErrorCode, ProxyKey, RpcError};

use crate::store::write_private;

static KEEPING: Mutex<()> = Mutex::new(());

#[derive(Serialize, Deserialize)]
struct Kept {
    sha: String,
    #[serde(default)]
    auto: bool,
    #[serde(flatten)]
    key: ProxyKey,
}

/// The keys file beside the state file.
pub struct Keys {
    file: PathBuf,
}

pub fn random_hex(bytes: usize) -> Result<String, RpcError> {
    let mut buf = vec![0; bytes];
    let read = fs::File::open("/dev/urandom").and_then(|mut f| f.read_exact(&mut buf));
    read.map_err(|e| RpcError::new(ErrorCode::Io, format!("/dev/urandom: {e}")))?;
    Ok(hex(&buf))
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().fold(String::new(), |mut s, b| {
        write!(s, "{b:02x}").ok();
        s
    })
}

fn sha(key: &str) -> String {
    hex(&Sha256::digest(key.as_bytes()))
}

fn is_live(key: &ProxyKey) -> bool {
    key.flow.as_ref().is_some_and(|f| f.state != State::Ended)
}

impl Keys {
    /// The keys beside the state file `state`.
    #[must_use]
    pub fn beside(state: &Path) -> Self {
        Self {
            file: state.with_file_name("proxy-keys.json"),
        }
    }

    fn all(&self) -> Vec<Kept> {
        let text = fs::read_to_string(&self.file).unwrap_or_default();
        serde_json::from_str(&text).unwrap_or_default()
    }

    fn update<T>(&self, f: impl FnOnce(&mut Vec<Kept>) -> T) -> Result<T, RpcError> {
        let _held = KEEPING.lock().unwrap_or_else(PoisonError::into_inner);
        let mut all = self.all();
        let out = f(&mut all);
        let json = serde_json::to_vec(&all).map_err(|e| RpcError::new(ErrorCode::Internal, e))?;
        let io = |e: std::io::Error| RpcError::new(ErrorCode::Io, e);
        write_private(&self.file, &json).map_err(io)?;
        Ok(out)
    }

    /// A new key, `issued`, for the run `run` on `terminal`.
    pub fn mint(
        &self,
        (terminal, run): (&str, &str),
        (provider, account): (&str, &str),
        auto: bool,
    ) -> Result<(String, ProxyKey), RpcError> {
        let secret = format!("shk-{}", random_hex(24)?);
        let sha = sha(&secret);
        let created = shed_core::clock::unix_now();
        let flow = Flow {
            state: State::Issued,
            since: created,
            row: String::new(),
            stuck: None,
        };
        let key = ProxyKey {
            id: sha.chars().take(8).collect(),
            terminal: terminal.to_owned(),
            provider: provider.to_owned(),
            account: account.to_owned(),
            created,
            run: run.to_owned(),
            flow: Some(flow),
        };
        let kept = Kept {
            sha,
            auto,
            key: key.clone(),
        };
        self.update(|all| all.push(kept))?;
        Ok((secret, key))
    }

    /// Every key, newest first.
    #[must_use]
    pub fn ls(&self) -> Vec<ProxyKey> {
        self.all().into_iter().rev().map(|k| k.key).collect()
    }

    /// The live key `secret` is, compared by its sha256.
    #[must_use]
    pub fn live(&self, secret: &str) -> Option<ProxyKey> {
        let sha = sha(secret);
        let found = self.all().into_iter().find(|k| k.sha == sha)?.key;
        is_live(&found).then_some(found)
    }

    /// The terminals of the live keys of runs on `auto` that `account` signs now.
    #[must_use]
    pub fn auto_on(&self, provider: &str, account: &str) -> Vec<String> {
        let on = |k: &Kept| {
            let key = &k.key;
            k.auto && is_live(key) && key.provider == provider && key.account == account
        };
        self.all()
            .into_iter()
            .filter(on)
            .map(|k| k.key.terminal)
            .collect()
    }

    fn change(&self, pick: impl Fn(&ProxyKey) -> bool, f: impl Fn(&mut ProxyKey)) -> usize {
        let changed = self.update(|all| {
            let live = all.iter_mut().map(|k| &mut k.key);
            let live = live.filter(|k| is_live(k) && pick(k));
            live.map(f).count()
        });
        changed.unwrap_or_default()
    }

    /// Key `id` moved to `flow`; its run answered with the terminal `terminal`.
    pub fn flowed(&self, id: &str, flow: &Flow<State>, terminal: Option<&str>) {
        let moved = self.update(|all| {
            for k in all.iter_mut().map(|k| &mut k.key).filter(|k| k.id == id) {
                k.flow = Some(flow.clone());
                if let Some(terminal) = terminal {
                    terminal.clone_into(&mut k.terminal);
                }
            }
        });
        moved.ok();
    }

    /// `terminal`'s key now signs with `account`'s token.
    pub fn repoint(&self, terminal: &str, account: &str) {
        self.change(
            |k| k.terminal == terminal,
            |k| account.clone_into(&mut k.account),
        );
    }
}

#[cfg(kani)]
mod laws {
    use super::*;

    #[kani::proof]
    fn only_an_issued_or_used_key_is_live() {
        let states = [State::Issued, State::InUse, State::Ended];
        let state = states[kani::any_where(|i: &usize| *i < states.len())];
        let flow = kani::any::<bool>().then(|| Flow {
            state,
            since: kani::any(),
            row: String::new(),
            stuck: None,
        });
        let live = flow.is_some() && state != State::Ended;
        let key = ProxyKey {
            id: String::new(),
            terminal: String::new(),
            provider: String::new(),
            account: String::new(),
            created: kani::any(),
            run: String::new(),
            flow,
        };
        assert!(is_live(&key) == live);
        core::mem::forget(key);
    }
}

#[cfg(test)]
mod props;

#[cfg(test)]
mod tests {
    use shed_proto::flow::{Flow, key::State};

    use super::Keys;
    use crate::store::tests::temp;

    fn at(state: State, row: &str) -> Flow<State> {
        Flow {
            state,
            since: 0,
            row: row.into(),
            stuck: None,
        }
    }

    #[test]
    fn only_a_key_s_sha256_is_kept_and_it_signs_until_its_flow_ends_it() {
        let dir = temp("keys");
        let keys = Keys::beside(&dir.path().join("state.json"));
        let (a, kept) = (keys.mint(("box/", "r1"), ("fake", "work"), true)).expect("minted");
        let (b, _) = (keys.mint(("box/b", "r2"), ("fake", "work"), false)).expect("minted");
        assert!(a.starts_with("shk-") && a.len() == 52, "{a}");
        let file = std::fs::read_to_string(dir.path().join("proxy-keys.json")).expect("file");
        assert!(!file.contains(&a) && !file.contains(&b), "{file}");
        assert!(
            file.contains(&kept.id) && file.contains("\"run\":\"r1\""),
            "{file}"
        );
        assert_eq!(keys.live(&a), Some(kept.clone()));
        assert_eq!(kept.flow.map(|f| f.state), Some(State::Issued));
        let in_use = at(State::InUse, "K1");
        keys.flowed(&kept.id, &in_use, Some("box/a"));
        assert_eq!(keys.auto_on("fake", "work"), ["box/a"]);
        keys.repoint("box/a", "spare");
        assert_eq!(keys.auto_on("fake", "spare"), ["box/a"]);
        assert!(keys.auto_on("fake", "work").is_empty());
        let ended = at(State::Ended, "K6");
        keys.flowed(&kept.id, &ended, None);
        assert_eq!(keys.live(&a), None);
        assert!(keys.live(&b).is_some());
        let shown = keys.ls().pop().expect("a's key");
        assert_eq!(
            (shown.terminal.as_str(), shown.run.as_str(), shown.flow),
            ("box/a", "r1", Some(ended))
        );
        assert_eq!(keys.live("shk-nope"), None);
    }
}
