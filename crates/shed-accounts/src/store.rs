use std::collections::BTreeMap;
use std::fs::{self, DirBuilder, OpenOptions};
use std::io::Write as _;
use std::os::unix::fs::{DirBuilderExt as _, OpenOptionsExt as _};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};

use serde::{Deserialize, Serialize};
use shed_proto::{
    Account, AccountAdd, AccountEnd, AccountState, Balance, Cost, Drift, EndPhase, ErrorCode,
    Money, Provider, RpcError, Spend, SpendSource, TokenInfo, Tokens, Usage, UsageDay, UsageParams,
    day_start,
};

use crate::token::{self, Token};

/// The name of the CLI's own default folder.
pub const DEFAULT: &str = "default";

static KEEPING: Mutex<()> = Mutex::new(());

const DAY: u64 = 86_400;

/// What shed last read of one account.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Reading {
    /// Signed in or out.
    pub state: AccountState,
    /// Who it is signed in as.
    pub who: Option<String>,
    /// The status line, redacted.
    pub line: String,
    /// When the status command ran.
    pub checked_at: Option<u64>,
    /// The last usage reading.
    pub usage: Option<Usage>,
    /// The last balance reading.
    #[serde(default)]
    pub balance: Option<Balance>,
    /// When its last limit ends.
    #[serde(default)]
    pub limited_until: Option<u64>,
    /// The `saved_at` of the token the proxy's upstream refused.
    #[serde(default)]
    pub rejected: Option<u64>,
    /// What the last drift check found.
    #[serde(default)]
    pub drift: Option<Drift>,
    /// `auto` picks it first while it is ready.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub preferred: bool,
    /// Its tokens and cost this month; only `spent` writes it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub spend: Option<Spend>,
    /// Its balance's drops this month; only `fell` writes it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fell: Option<Spend>,
    /// Its tokens and cost by day (`YYYY-MM-DD`), then ACP agent id; only `spent` and `age` write it.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub daily: BTreeMap<String, BTreeMap<String, Used>>,
    /// A session's auth failure; only `unauthed` writes it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unauthed: Option<Unauthed>,
    /// Its end date; only `set_ends`, `signed_in` and `ending` write it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ends: Option<Ends>,
}

/// Tokens and what they cost.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Used {
    /// The tokens.
    pub tokens: Tokens,
    /// What they cost.
    pub cost: Cost,
}

/// The owner's end date for an account.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Ends {
    /// `YYYY-MM-DD`, in UTC.
    pub on: String,
    /// The owner was warned it is ending.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub warned: bool,
}

impl Ends {
    fn shown(&self, token: Option<&TokenInfo>, now: u64) -> Option<AccountEnd> {
        let day = day_start(&self.on)?;
        let fresh_token = token.is_some_and(|t| t.saved_at.saturating_add(DAY) >= day);
        (!fresh_token).then(|| AccountEnd {
            on: self.on.clone(),
            phase: EndPhase::of(day, now),
        })
    }
}

/// A live session on the account said its login is gone.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Unauthed {
    /// The session that said it.
    pub session: String,
    /// When, in unix seconds.
    pub at: u64,
}

impl Unauthed {
    fn cleared(&self, reading: &Reading, token: Option<&TokenInfo>) -> bool {
        let signed_in =
            reading.state == AccountState::Ready && reading.checked_at.is_some_and(|t| t > self.at);
        signed_in || token.is_some_and(|t| t.saved_at > self.at)
    }
}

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

fn total(
    slot: &mut Option<Spend>,
    month: &str,
    tokens: Tokens,
    cost: Option<Money>,
    source: SpendSource,
) {
    *slot = Some(match slot.take() {
        Some(s) => s.plus(month, tokens, cost),
        None => Spend::new(month, tokens, cost, source),
    });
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

/// The record's `setup_files` that `folder` holds.
#[must_use]
pub fn setup(provider: &Provider, folder: &Path) -> Vec<String> {
    let held = |f: &&String| holds(&provider.setup_ignore, folder, f);
    provider.setup_files.iter().filter(held).cloned().collect()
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

fn line(
    provider: &Provider,
    folder: Option<&Path>,
    drift: Option<Drift>,
    status: String,
) -> String {
    let file = (provider.credentials.as_ref()).map_or("", |c| c.file.as_str());
    let login = provider.login.as_deref().unwrap_or_default();
    let set = match (&provider.config_dir_var, folder) {
        (Some(var), Some(f)) => format!("{var}='{}' ", f.display()),
        _ => String::new(),
    };
    match drift {
        Some(Drift::Drifted) => format!(
            "keychain and {file} disagree: run {set}{login} in a Terminal on this Mac's desktop session"
        ),
        Some(Drift::Unknown) => "keychain not readable: drift unknown".to_owned(),
        _ => status,
    }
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

    fn readings_file(&self) -> PathBuf {
        self.root.join("accounts.json")
    }

    fn readings(&self) -> BTreeMap<String, Reading> {
        let text = fs::read_to_string(self.readings_file()).unwrap_or_default();
        serde_json::from_str(&text).unwrap_or_default()
    }

    fn update(&self, f: impl FnOnce(&mut BTreeMap<String, Reading>)) -> Result<(), RpcError> {
        let _held = KEEPING.lock().unwrap_or_else(PoisonError::into_inner);
        let mut all = self.readings();
        f(&mut all);
        let file = self.readings_file();
        let json = serde_json::to_vec(&all).map_err(|e| RpcError::new(ErrorCode::Internal, e))?;
        Self::made(&self.root)?;
        write_private(&file, &json).map_err(io(&file))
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

    pub fn account(&self, provider: &Provider, name: &str) -> Result<Account, RpcError> {
        self.account_at(provider, name, shed_core::clock::unix_now())
    }

    pub(crate) fn account_at(
        &self,
        provider: &Provider,
        name: &str,
        now: u64,
    ) -> Result<Account, RpcError> {
        let folder = self.folder(provider, name)?;
        let key = format!("{}/{name}", provider.agent);
        let reading = self.readings().remove(&key).unwrap_or_default();
        let days = provider.token.as_ref().map(|t| t.days);
        let token = token::info(&self.token_file(provider, name), days).map(|t| TokenInfo {
            rejected: reading.rejected == Some(t.saved_at),
            ..t
        });
        let limited_until = (reading.limited_until).filter(|t| *t > now);
        let ends = (reading.ends.as_ref()).and_then(|e| e.shown(token.as_ref(), now));
        let drifted = reading.drift == Some(Drift::Drifted);
        let unauthed = (reading.unauthed.as_ref()).filter(|u| !u.cleared(&reading, token.as_ref()));
        let state = match reading.state {
            _ if drifted => AccountState::Drifted,
            _ if unauthed.is_some() => AccountState::SignedOut,
            _ if limited_until.is_some() => AccountState::Limited,
            AccountState::SignedOut if token.is_some_and(|t| !t.rejected) => AccountState::Ready,
            state => state,
        };
        let status = match unauthed {
            Some(u) => format!("auth required (session {}, at {})", u.session, u.at),
            None => reading.line,
        };
        let line = line(provider, folder.as_deref(), reading.drift, status);
        Ok(Account {
            provider: provider.agent.clone(),
            name: name.to_owned(),
            adopted: fs::read_link(self.entry(provider, name)).is_ok(),
            setup: folder
                .as_deref()
                .map(|f| setup(provider, f))
                .unwrap_or_default(),
            folder,
            state,
            who: reading.who,
            line,
            drift: reading.drift,
            checked_at: reading.checked_at,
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
        names
            .filter_map(|n| self.account_at(provider, &n, now).ok())
            .collect()
    }

    pub fn keep(&self, provider: &Provider, name: &str, reading: Reading) -> Result<(), RpcError> {
        let key = format!("{}/{name}", provider.agent);
        self.update(|all| {
            let was = all.get(&key);
            let spend = was.and_then(|r| r.spend.clone());
            let fell = was.and_then(|r| r.fell.clone());
            let daily = was.map(|r| r.daily.clone()).unwrap_or_default();
            let unauthed = was.and_then(|r| r.unauthed.clone());
            let ends = was.and_then(|r| r.ends.clone());
            all.insert(
                key,
                Reading {
                    spend,
                    fell,
                    daily,
                    unauthed,
                    ends,
                    ..reading
                },
            );
        })
    }

    /// Adds `agent`'s `tokens` costing `cost` on `day` (`YYYY-MM-DD`) to the account's day and, for an API-key account, its month.
    pub fn spent(
        &self,
        provider: &Provider,
        name: &str,
        (agent, day): (&str, &str),
        tokens: Tokens,
        cost: Option<Money>,
    ) -> Result<(), RpcError> {
        self.folder(provider, name)?;
        let key = format!("{}/{name}", provider.agent);
        let month = crate::check::month_of(day);
        let key_only = provider.config_dir_var.is_none();
        self.update(|all| {
            let reading = all.entry(key).or_default();
            let used = reading.daily.entry(day.to_owned()).or_default();
            let was = used.remove(agent);
            let now = match was {
                Some(u) => Used {
                    tokens: u.tokens.plus(tokens),
                    cost: u.cost.plus(cost.clone()),
                },
                None => Used {
                    tokens,
                    cost: Cost::of(cost.clone()),
                },
            };
            used.insert(agent.to_owned(), now);
            if key_only {
                total(&mut reading.spend, month, tokens, cost, SpendSource::Usage);
            }
        })
    }

    /// The rows of `p`'s days that pass its filters, by day, provider, account and agent.
    #[must_use]
    pub fn days(&self, p: &UsageParams) -> Vec<UsageDay> {
        let mut rows = Vec::new();
        for (key, reading) in self.readings() {
            let Some((provider, account)) = key.split_once('/') else {
                continue;
            };
            for (day, agents) in reading.daily {
                for (agent, used) in agents {
                    let row = UsageDay {
                        day: day.clone(),
                        provider: provider.to_owned(),
                        account: account.to_owned(),
                        agent,
                        tokens: used.tokens,
                        cost: used.cost,
                    };
                    if p.keeps(&row) {
                        rows.push(row);
                    }
                }
            }
        }
        rows.sort_by(|a, b| {
            (&a.day, &a.provider, &a.account, &a.agent).cmp(&(
                &b.day,
                &b.provider,
                &b.account,
                &b.agent,
            ))
        });
        rows
    }

    /// Drops the days more than `keep_days` before `today` (`YYYY-MM-DD`); writes nothing when none is.
    pub fn age(&self, today: &str, keep_days: u64) -> Result<(), RpcError> {
        let Some(cut) = day_start(today).map(|t| t.saturating_sub(keep_days.saturating_mul(DAY)))
        else {
            return Ok(());
        };
        let old = |day: &String| day_start(day).is_none_or(|t| t < cut);
        let any = |r: &Reading| r.daily.keys().any(old);
        if !self.readings().values().any(any) {
            return Ok(());
        }
        self.update(|all| {
            for reading in all.values_mut() {
                reading.daily.retain(|day, _| !old(day));
            }
        })
    }

    pub fn fell(
        &self,
        provider: &Provider,
        name: &str,
        month: &str,
        drop: Money,
    ) -> Result<(), RpcError> {
        self.folder(provider, name)?;
        let key = format!("{}/{name}", provider.agent);
        self.update(|all| {
            let fell = &mut all.entry(key).or_default().fell;
            let none = Tokens::default();
            total(fell, month, none, Some(drop), SpendSource::Balance);
        })
    }

    /// Marks the account signed out: `session` said its login is gone at `at`.
    pub fn unauthed(
        &self,
        provider: &Provider,
        name: &str,
        session: &str,
        at: u64,
    ) -> Result<(), RpcError> {
        self.folder(provider, name)?;
        let key = format!("{}/{name}", provider.agent);
        let session = session.to_owned();
        self.update(|all| all.entry(key).or_default().unauthed = Some(Unauthed { session, at }))
    }

    /// Sets the account's end date (`YYYY-MM-DD`, UTC), or clears it.
    pub fn set_ends(
        &self,
        provider: &Provider,
        name: &str,
        on: Option<&str>,
    ) -> Result<(), RpcError> {
        self.folder(provider, name)?;
        if on.is_some_and(|d| day_start(d).is_none()) {
            return Err(bad("an end date is YYYY-MM-DD"));
        }
        let key = format!("{}/{name}", provider.agent);
        self.update(|all| {
            let reading = all.entry(key).or_default();
            let same = |e: &&Ends| Some(e.on.as_str()) == on;
            let warned = reading.ends.as_ref().filter(same).is_some_and(|e| e.warned);
            reading.ends = on.map(|on| Ends {
                on: on.to_owned(),
                warned,
            });
        })
    }

    /// A sign-in at `at`: it clears an end date whose last day has begun.
    pub fn signed_in(&self, provider: &Provider, name: &str, at: u64) -> Result<(), RpcError> {
        let key = format!("{}/{name}", provider.agent);
        self.update(|all| {
            let Some(reading) = all.get_mut(&key) else {
                return;
            };
            let day = reading.ends.as_ref().and_then(|e| day_start(&e.on));
            if day.is_some_and(|d| EndPhase::of(d, at) != EndPhase::Ends) {
                reading.ends = None;
            }
        })
    }

    /// The warning for an account whose end date's last day has begun at `now`, once per date.
    pub fn ending(
        &self,
        provider: &Provider,
        name: &str,
        now: u64,
    ) -> Result<Option<String>, RpcError> {
        if (self.reading(provider, name).ends).is_none_or(|e| e.warned) {
            return Ok(None);
        }
        let account = self.account_at(provider, name, now)?;
        let Some(end) = account.ends.filter(|e| e.phase != EndPhase::Ends) else {
            return Ok(None);
        };
        let key = format!("{}/{name}", provider.agent);
        let mut fresh = false;
        self.update(|all| {
            let held = all.get_mut(&key).and_then(|r| r.ends.as_mut());
            if let Some(ends) = held.filter(|e| e.on == end.on && !e.warned) {
                (ends.warned, fresh) = (true, true);
            }
        })?;
        let why = format!(
            "account {}/{name} ends {}: auto no longer picks it; sign in again or set a later date",
            provider.agent, end.on
        );
        Ok(fresh.then_some(why))
    }

    pub fn reject(&self, provider: &Provider, name: &str) -> Result<bool, RpcError> {
        let Some(saved_at) =
            token::info(&self.token_file(provider, name), None).map(|t| t.saved_at)
        else {
            return Ok(false);
        };
        let key = format!("{}/{name}", provider.agent);
        let mut fresh = false;
        self.update(|all| {
            let reading = all.entry(key).or_default();
            fresh = reading.rejected != Some(saved_at);
            reading.rejected = Some(saved_at);
        })?;
        Ok(fresh)
    }

    pub fn prefer(&self, provider: &Provider, name: Option<&str>) -> Result<(), RpcError> {
        let ours = format!("{}/", provider.agent);
        self.update(|all| {
            for (key, reading) in all.iter_mut() {
                reading.preferred &= !key.starts_with(&ours);
            }
            if let Some(name) = name {
                all.entry(format!("{ours}{name}")).or_default().preferred = true;
            }
        })
    }

    /// What shed last read of the account.
    #[must_use]
    pub fn reading(&self, provider: &Provider, name: &str) -> Reading {
        let key = format!("{}/{name}", provider.agent);
        self.readings().remove(&key).unwrap_or_default()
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

    use shed_proto::{
        AccountAdd, AccountState, Cost, EndPhase, ErrorCode, Money, Provider, Tokens, UsageParams,
    };

    use super::{Reading, Store};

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

    fn add(name: &str, folder: Option<&Path>) -> AccountAdd {
        AccountAdd {
            provider: "fake".into(),
            name: name.into(),
            folder: folder.map(Path::to_path_buf),
            token_file: None,
            machine: None,
        }
    }

    #[test]
    fn readings_on_two_days_and_two_agents_roll_up_per_day_and_agent_and_age_out() {
        let dir = temp("store-daily");
        let store = Store::beside(&dir.path().join("state.json"));
        let p = provider();
        for name in ["a", "b"] {
            store.add(&p, &add(name, None)).expect("added");
        }
        let usd = |amount| {
            Some(Money {
                amount,
                currency: "USD".into(),
            })
        };
        let t = |input, output| Tokens {
            input,
            output,
            ..Tokens::default()
        };
        for (name, agent, day, tokens, cost) in [
            ("a", "x-acp", "2026-12-01", t(100, 10), usd(0.5)),
            ("a", "x-acp", "2026-12-01", t(50, 5), usd(0.25)),
            ("a", "y-acp", "2026-12-01", t(7, 1), None),
            ("a", "x-acp", "2026-12-02", t(1, 1), usd(0.125)),
            ("b", "y-acp", "2026-12-02", t(3, 3), usd(1.0)),
        ] {
            store
                .spent(&p, name, (agent, day), tokens, cost)
                .expect("spent");
        }
        store.keep(&p, "a", Reading::default()).expect("kept");
        let rows = |from: &str, to: &str, account: Option<&str>, agent: Option<&str>| {
            let params = UsageParams {
                from: from.into(),
                to: to.into(),
                account: account.map(Into::into),
                agent: agent.map(Into::into),
            };
            (store.days(&params).into_iter())
                .map(|r| (r.day, r.provider, r.account, r.agent, r.tokens, r.cost))
                .collect::<Vec<_>>()
        };
        let row = |day: &str, account: &str, agent: &str, tokens, cost| {
            let (day, provider) = (day.to_owned(), "fake".to_owned());
            (
                day,
                provider,
                account.into(),
                agent.into(),
                tokens,
                Cost::of(cost),
            )
        };
        let all = vec![
            row("2026-12-01", "a", "x-acp", t(150, 15), usd(0.75)),
            row("2026-12-01", "a", "y-acp", t(7, 1), None),
            row("2026-12-02", "a", "x-acp", t(1, 1), usd(0.125)),
            row("2026-12-02", "b", "y-acp", t(3, 3), usd(1.0)),
        ];
        assert_eq!(rows("2026-11-01", "2026-12-31", None, None), all);
        assert_eq!(rows("2026-12-02", "2026-12-02", None, None), all[2..]);
        assert_eq!(rows("2026-12-01", "2026-12-02", Some("b"), None), all[3..]);
        let y = rows("2026-12-01", "2026-12-02", None, Some("y-acp"));
        assert_eq!(y, [all[1].clone(), all[3].clone()]);
        assert_eq!(store.account(&p, "a").expect("a").spend, None);
        store.age("2026-12-31", 29).expect("aged");
        assert_eq!(rows("2026-11-01", "2026-12-31", None, None), all[2..]);
        let file = dir.path().join("accounts/accounts.json");
        let written = fs::metadata(&file)
            .and_then(|m| m.modified())
            .expect("mtime");
        store.age("2026-12-31", 29).expect("aged again");
        let again = fs::metadata(&file)
            .and_then(|m| m.modified())
            .expect("mtime");
        assert_eq!(written, again);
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
    fn a_session_s_auth_failure_holds_until_a_later_sign_in() {
        let dir = temp("store-unauthed");
        let store = Store::beside(&dir.path().join("state.json"));
        let p = provider();
        let ready = |checked_at| super::Reading {
            state: AccountState::Ready,
            checked_at: Some(checked_at),
            line: "in".into(),
            ..super::Reading::default()
        };
        for name in ["a", "b"] {
            store.add(&p, &add(name, None)).expect("added");
            store.keep(&p, name, ready(100)).expect("kept");
        }
        store.prefer(&p, Some("a")).expect("preferred");
        let pick = || crate::choice::pick(&store.ls(&p), None, 0).expect("picked");
        assert_eq!(pick(), "a");
        store.unauthed(&p, "a", "l", 200).expect("marked");
        let a = || store.account(&p, "a").expect("read");
        assert_eq!(a().state, AccountState::SignedOut);
        assert_eq!(a().line, "auth required (session l, at 200)");
        assert_eq!(pick(), "b");
        assert_eq!(
            store.account(&p, "b").expect("b").state,
            AccountState::Ready
        );
        store.keep(&p, "a", ready(150)).expect("an earlier reading");
        assert_eq!(a().state, AccountState::SignedOut);
        let token = store.token_file(&p, "a");
        let saved = |at| {
            fs::write(&token, "t").expect("token");
            let file = fs::File::options().write(true).open(&token).expect("open");
            let at = std::time::UNIX_EPOCH + std::time::Duration::from_secs(at);
            file.set_modified(at).expect("mtime");
        };
        saved(190);
        assert_eq!(a().state, AccountState::SignedOut, "a token already there");
        saved(250);
        assert_eq!(a().state, AccountState::Ready, "a new token");
        fs::remove_file(&token).expect("rm");
        assert_eq!(a().state, AccountState::SignedOut);
        store.keep(&p, "a", ready(201)).expect("a later reading");
        assert_eq!(
            (a().state, a().line),
            (AccountState::Ready, "in".to_owned())
        );
        assert_eq!(pick(), "a");
    }

    #[test]
    fn auto_skips_an_account_from_the_day_before_its_end_and_warns_once() {
        let dir = temp("store-ends");
        let store = Store::beside(&dir.path().join("state.json"));
        let p = provider();
        let ready = super::Reading {
            state: AccountState::Ready,
            checked_at: Some(100),
            ..super::Reading::default()
        };
        for name in ["a", "b"] {
            store.add(&p, &add(name, None)).expect("added");
            store.keep(&p, name, ready.clone()).expect("kept");
        }
        store.prefer(&p, Some("a")).expect("preferred");
        let end = shed_proto::day_start("2027-01-01").expect("a date");
        let (before, inside) = (end - super::DAY - 1, end - super::DAY);
        let pick = |now| crate::choice::pick(&store.ls_at(&p, now), None, now).expect("picked");
        let phase = |now| {
            store
                .account_at(&p, "a", now)
                .expect("a")
                .ends
                .map(|e| e.phase)
        };
        assert!(store.set_ends(&p, "a", Some("2027-1-1")).is_err());
        store.set_ends(&p, "a", Some("2027-01-01")).expect("set");
        store
            .keep(&p, "a", ready.clone())
            .expect("a reading keeps it");
        assert_eq!(phase(before), Some(EndPhase::Ends));
        assert_eq!(pick(before), "a");
        assert_eq!(store.ending(&p, "a", before).expect("read"), None);
        assert_eq!(phase(inside), Some(EndPhase::Ending));
        assert_eq!(phase(end), Some(EndPhase::Ended));
        assert_eq!(pick(inside), "b");
        let warned = store.ending(&p, "a", inside).expect("read");
        assert!(warned.is_some_and(|w| w.starts_with("account fake/a ends 2027-01-01")));
        assert_eq!(store.ending(&p, "a", inside + 60).expect("read"), None);
        store
            .set_ends(&p, "a", Some("2027-01-01"))
            .expect("the same date");
        assert_eq!(store.ending(&p, "a", inside + 120).expect("read"), None);
        store
            .signed_in(&p, "a", before)
            .expect("an earlier sign-in");
        assert_eq!(phase(inside), Some(EndPhase::Ending));
        store.signed_in(&p, "a", inside + 180).expect("a sign-in");
        assert_eq!(phase(inside), None);
        assert_eq!(pick(inside), "a");
        store
            .set_ends(&p, "a", Some("2027-01-01"))
            .expect("set again");
        assert_eq!(pick(inside), "b");
        store
            .set_ends(&p, "a", Some("2027-02-01"))
            .expect("a later date");
        assert_eq!(pick(inside), "a");
        let later = shed_proto::day_start("2027-02-01").expect("a date") - super::DAY;
        assert!(store.ending(&p, "a", later).expect("read").is_some());
        let token = store.token_file(&p, "a");
        fs::write(&token, "t").expect("token");
        let file = fs::File::options().write(true).open(&token).expect("open");
        let saved = std::time::UNIX_EPOCH + std::time::Duration::from_secs(later + 1);
        file.set_modified(saved).expect("mtime");
        assert_eq!(phase(later + 2), None, "a new token");
        store.set_ends(&p, "b", None).expect("cleared");
        assert_eq!(store.account_at(&p, "b", inside).expect("b").ends, None);
    }

    #[test]
    fn one_account_is_preferred_and_none_clears_it() {
        let dir = temp("store-prefer");
        let store = Store::beside(&dir.path().join("state.json"));
        let p = provider();
        for name in ["a", "b"] {
            store.add(&p, &add(name, None)).expect("added");
        }
        let preferred = |store: &Store| -> Vec<_> {
            let held = store.ls(&p).into_iter().filter(|a| a.preferred);
            held.map(|a| a.name).collect()
        };
        store.prefer(&p, Some("a")).expect("a");
        store.prefer(&p, Some("b")).expect("b");
        assert_eq!(preferred(&store), ["b"]);
        store.prefer(&p, None).expect("cleared");
        assert!(preferred(&store).is_empty());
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
        let ready = super::Reading {
            state: AccountState::Ready,
            ..super::Reading::default()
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
