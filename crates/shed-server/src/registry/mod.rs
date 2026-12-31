use crate::call::{internal, invalid};
use crate::stats::Stats;
use shed_core::Terminal;
use shed_proto::flow::FlowReport;
use shed_proto::flow::terminal::{Action, Terminal as Table};
use shed_proto::{ErrorCode, LsParams, RpcError, SOURCE, TerminalInfo};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

mod account;
mod acp;
mod adopt;
mod answer;
mod exit;
mod family;
mod guard;
mod handover;
mod io;
mod life;
mod load;
mod log;
pub(crate) mod procs;
mod read;
pub(crate) mod run;
mod send;
mod stream;
mod warm;

use crate::lane::sessions;
use crate::providers::Catalog;
use crate::{Hooks, Paths};
use account::On;
pub(crate) use account::{Moving, moved_to};
use handover::Handed;
use load::history;
use log::{Change, Entry, Log};
pub(crate) use log::{answering, keep_saved};
pub(crate) use stream::Stream;

pub(crate) const GRACE: Duration = Duration::from_secs(2);

pub(crate) struct Registry {
    entries: BTreeMap<String, Entry>,
    pub(crate) path: PathBuf,
    pub(crate) config: PathBuf,
    pub(crate) providers: PathBuf,
    socket: PathBuf,
    pub(crate) log: Log,
    pub(crate) stats: Stats,
    handed: Option<Handed>,
    pub(crate) control: Option<Arc<crate::handover::Control>>,
    pub(crate) hooks: Option<Hooks>,
    pub(crate) life: Arc<Mutex<FlowReport>>,
    acts: Vec<(String, Option<i32>, Action)>,
    runs: u64,
    pub(crate) clients: BTreeMap<String, (u32, u64)>,
    pub(crate) slots: Arc<crate::slots::Held>,
    preparing: BTreeMap<String, run::Reserved>,
}

impl Registry {
    pub(crate) fn run_of(&self, name: &str, run: Option<&str>) -> Result<TerminalInfo, RpcError> {
        let info = self.kept(name)?;
        let ours = run.is_none_or(|run| run == info.id);
        ours.then_some(info).ok_or_else(|| not_found(name))
    }

    fn new(path: &Path, socket: &Path) -> Self {
        Self {
            entries: BTreeMap::new(),
            path: path.to_owned(),
            config: path.with_file_name("config.toml"),
            providers: path.with_file_name("providers"),
            socket: socket.to_owned(),
            log: Log {
                state: path.to_owned(),
                ..Log::default()
            },
            stats: Stats::load(&path.with_file_name("stats.json")),
            handed: None,
            control: None,
            hooks: None,
            life: crate::flows::driven::<Table>(),
            acts: Vec::new(),
            runs: 0,
            clients: BTreeMap::new(),
            slots: crate::slots::Held::load(&path.with_file_name("slots.json")),
            preparing: BTreeMap::new(),
        }
    }
}

fn not_found(name: &str) -> RpcError {
    RpcError::new(ErrorCode::NoSuchTerminal, name)
}

fn asked(p: &LsParams, info: &TerminalInfo) -> bool {
    let parent = info.parent.as_ref().map(|p| &p.name);
    (p.labels.iter()).all(|(k, v)| info.labels.get(k) == Some(v))
        && (p.parent.is_none() || parent == p.parent.as_ref())
}

fn redact(mut info: TerminalInfo) -> TerminalInfo {
    if info.redacted {
        info.reported = info.reported.as_ref().and_then(crate::events::redacted);
        info.records = info
            .records
            .iter()
            .filter_map(crate::events::redacted)
            .collect();
    }
    info
}

impl Entry {
    fn session_id(&self) -> Option<&str> {
        let id = self.info.session.as_ref().map(|s| s.id.as_str());
        id.filter(|id| !id.is_empty())
    }

    fn view(&self) -> TerminalInfo {
        let mut info = redact(TerminalInfo {
            resources: self.resources,
            ..self.info.clone()
        });
        let idle = ["done", "idle", "hibernated"];
        let reported = info.reported.as_ref().map(|r| r.state.as_str());
        if let Some(s) =
            (info.session.as_mut()).filter(|_| reported.is_some_and(|r| idle.contains(&r)))
        {
            let warm = s.cache_warm(shed_core::clock::unix_now());
            s.cache_likely = warm.map(|w| if w { "warm" } else { "cold" }.to_owned());
        }
        info
    }
}

impl Registry {
    pub(crate) fn paths(&self) -> Paths {
        Paths {
            socket: self.socket.clone(),
            state: self.path.clone(),
            config: self.config.clone(),
        }
    }

    pub(crate) fn store(&self) -> shed_accounts::Store {
        shed_accounts::Store::beside(&self.path)
    }

    pub(crate) fn catalog(&self) -> Catalog {
        Catalog::load(&self.providers).0
    }

    fn entry(&self, name: &str) -> Result<&Entry, RpcError> {
        self.settled(name)?;
        self.entries.get(name).ok_or_else(|| not_found(name))
    }

    pub(crate) fn live(&self, name: &str) -> Result<&Arc<Terminal>, RpcError> {
        let entry = self.entry(name)?;
        match &entry.term {
            Some(term) if entry.live() => Ok(term),
            _ => Err(RpcError::new(
                ErrorCode::NoSuchTerminal,
                format!("{name} has exited"),
            )),
        }
    }

    fn acp(&self, name: &str) -> Result<(&str, &TerminalInfo), RpcError> {
        let info = &self.entry(name)?.info;
        let not = || invalid(format!("{name} is not an ACP terminal"));
        Ok((info.acp.as_deref().ok_or_else(not)?, info))
    }

    pub(crate) fn named(&self, name: &str) -> String {
        let mut entries = self.entries.values();
        let taker = (!self.entries.contains_key(name))
            .then(|| entries.find(|e| e.was.as_deref() == Some(name)))
            .flatten();
        taker.map_or_else(|| name.to_owned(), |e| e.info.name.clone())
    }

    pub(crate) fn fresh(&self, name: &str) -> Option<Arc<Terminal>> {
        let entry = self.entries.get(name).filter(|e| e.was.is_none())?;
        entry.term.clone().filter(|_| entry.live())
    }

    fn files(&self, name: &str) -> [Option<PathBuf>; 2] {
        let lent = Some(crate::lane::pty_socket(&self.socket, name));
        [history(&self.path, name).log, lent]
    }

    pub(crate) fn ls(&self, p: &LsParams) -> Vec<TerminalInfo> {
        self.entries
            .values()
            .filter(|e| asked(p, &e.info))
            .map(Entry::view)
            .collect()
    }

    pub(crate) fn get(&self, name: &str) -> Result<TerminalInfo, RpcError> {
        Ok(self.entry(name)?.view())
    }

    pub(crate) fn kept(&self, name: &str) -> Result<TerminalInfo, RpcError> {
        let entry = self.entries.get(name).ok_or_else(|| not_found(name))?;
        Ok(entry.view())
    }

    pub(crate) fn set_labels(
        &mut self,
        name: &str,
        changes: &[String],
    ) -> Result<TerminalInfo, RpcError> {
        let mut labels = self.entry(name)?.info.labels.clone();
        for change in changes {
            let (key, value) = change
                .split_once('=')
                .map_or((change.as_str(), None), |(k, v)| (k, Some(v)));
            if key.is_empty() {
                return Err(invalid(format!("{change}: label keys must be non-empty")));
            }
            if key == SOURCE {
                return Err(invalid(format!(
                    "{SOURCE} is the server's stamp, not a label"
                )));
            }
            match value {
                Some(value) => labels.insert(key.to_owned(), value.to_owned()),
                None => labels.remove(key),
            };
        }
        let entry = self.entries.get_mut(name).ok_or_else(|| not_found(name))?;
        self.log.append(entry, Change::Labels(labels));
        let info = entry.view();
        self.stamp_session(name, sessions::BRIEF);
        Ok(self.saved(info))
    }

    fn stamp_session(&mut self, name: &str, within: Duration) {
        let entry = self.entries.get_mut(name);
        let Some(entry) = entry.filter(|e| e.info.acp.is_some()) else {
            return;
        };
        let (info, known) = (&entry.info, entry.session_id());
        let on = (&info.labels, info.source.as_deref());
        let late = known.is_none_or(|id| !sessions::stamp(&self.path, id, on, within));
        if entry.unstamped != late {
            self.log.set(entry, |held| held.unstamped = late);
        }
    }

    pub(crate) fn stamp_late(&mut self) {
        let due = |e: &&Entry| e.unstamped && e.session_id().is_some();
        let due = self.entries.values().filter(due);
        let due: Vec<String> = due.map(|e| e.info.name.clone()).collect();
        for name in due {
            self.stamp_session(&name, Duration::ZERO);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use shed_core::Terminal;

    use std::fs;

    use std::path::{Path, PathBuf};
    use std::sync::Arc;

    pub(super) fn dir(name: &str) -> PathBuf {
        crate::temp_dir(&format!("registry-{name}"))
    }

    pub(super) fn sleeper(registry: &mut Registry, name: &str) -> Arc<Terminal> {
        let run = serde_json::json!({"name": name, "cwd": "/", "cmd": ["sleep", "100"]});
        registry
            .run(serde_json::from_value(run).unwrap(), "test")
            .unwrap();
        Arc::clone(registry.live(name).unwrap())
    }

    #[test]
    fn an_exit_code_is_its_own_or_128_past_its_signal() {
        use std::os::unix::process::ExitStatusExt as _;
        let code = |raw| exit::exit_code(shed_core::runner::ExitStatus::from_raw(raw));
        for (raw, want) in [(0, 0), (3 << 8, 3), (255 << 8, 255), (9, 137), (15, 143)] {
            assert_eq!(code(raw), Some(want), "status {raw:#x}");
        }
    }

    pub(super) fn saved(path: &Path) -> serde_json::Value {
        serde_json::from_slice(&fs::read(path).unwrap()).unwrap()
    }
}
