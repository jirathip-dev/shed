use super::Entry;
use crate::registry::{Registry, handover::Handed};
use serde::{Deserialize, Serialize};
use shed_proto::TerminalInfo;
use std::cell::Cell;
use std::fs;
use std::io::{self, Write};
use std::mem::take;
use std::os::unix::fs::{DirBuilderExt as _, OpenOptionsExt as _};
use std::path::Path;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;
use tokio::sync::Notify;

const FILE_VERSION: u32 = 2;

const SAVE_EVERY: Duration = Duration::from_millis(500);

#[derive(Default, Serialize, Deserialize)]
pub(in crate::registry) struct StateFile {
    pub(in crate::registry) version: u32,
    #[serde(default)]
    pub(in crate::registry) seq: u64,
    pub(in crate::registry) terminals: Vec<Held>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(in crate::registry) handover: Option<Handed>,
}

#[derive(Clone, Serialize, Deserialize)]
pub(in crate::registry) struct Held {
    #[serde(flatten)]
    pub(in crate::registry) info: TerminalInfo,
    #[serde(default, skip_serializing)]
    pub(in crate::registry) state: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(in crate::registry) leader: Option<i32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(in crate::registry) recipe: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(in crate::registry) was: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub(in crate::registry) notes: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(in crate::registry) speaks: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(in crate::registry) tools: Option<shed_proto::Tools>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub(in crate::registry) unstamped: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(in crate::registry) file_at: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(in crate::registry) account_id: Option<String>,
}

#[derive(Default)]
pub(crate) struct Saver {
    dirty: Arc<Notify>,
    urgent: Arc<Notify>,
    changes: u64,
    wanted: u64,
    closing: bool,
    written: tokio::sync::watch::Sender<u64>,
    file: Arc<Mutex<u64>>,
}

impl Saver {
    pub(in crate::registry) fn changed(&mut self, urgent: bool) {
        self.changes += 1;
        self.dirty.notify_one();
        if urgent {
            self.wanted = self.changes;
            CHANGED.try_with(|c| c.set(self.changes)).ok();
            self.urgent.notify_one();
        }
    }

    pub(crate) fn flushed(&self) -> impl Future<Output = ()> + Send + use<> {
        self.flushed_to(self.wanted)
    }

    pub(crate) fn flushed_to(&self, wanted: u64) -> impl Future<Output = ()> + Send + use<> {
        let mut written = self.written.subscribe();
        async move {
            written.wait_for(|w| *w >= wanted).await.ok();
        }
    }
}

tokio::task_local! {
    static CHANGED: Cell<u64>;
}

pub(crate) async fn answering<T>(request: impl Future<Output = T>) -> (T, u64) {
    CHANGED
        .scope(Cell::new(0), async {
            (request.await, CHANGED.with(Cell::get))
        })
        .await
}

pub(crate) async fn keep_saved(registry: Arc<Mutex<Registry>>) {
    let (dirty, urgent) = {
        let saver = &crate::lock(&registry).log.saver;
        (Arc::clone(&saver.dirty), Arc::clone(&saver.urgent))
    };
    loop {
        dirty.notified().await;
        let (path, file, generation, closing, turn) = {
            let mut reg = crate::lock(&registry);
            let saver = &reg.log.saver;
            let (changes, closing) = (saver.changes, saver.closing);
            let turn = Arc::clone(&saver.file);
            if changes == *saver.written.borrow() && !closing {
                continue;
            }
            (reg.path.clone(), reg.state_file(), changes, closing, turn)
        };
        let write = move || write_newer(&turn, generation, &path, &file).ok();
        tokio::task::spawn_blocking(write).await.ok();
        crate::lock(&registry)
            .log
            .saver
            .written
            .send_replace(generation);
        if closing {
            return;
        }
        tokio::select! {
            () = shed_core::clock::rest(SAVE_EVERY) => {}
            () = urgent.notified() => {}
        }
    }
}

fn write_newer(
    last: &Mutex<u64>,
    generation: u64,
    path: &Path,
    file: &StateFile,
) -> io::Result<()> {
    let mut last = last.lock().unwrap_or_else(PoisonError::into_inner);
    if generation >= *last {
        write_state(path, file)?;
        *last = generation;
    }
    Ok(())
}

pub(in crate::registry) fn write_state(path: &Path, file: &StateFile) -> io::Result<()> {
    if let Some(dir) = path.parent() {
        fs::DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(dir)?;
    }
    let tmp = path.with_extension("json.tmp");
    let f = fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .mode(0o600)
        .open(&tmp)?;
    let mut w = io::BufWriter::new(f);
    serde_json::to_writer(&mut w, file)?;
    w.write_all(b"\n")?;
    w.flush()?;
    w.into_inner()?.sync_all()?;
    fs::rename(&tmp, path)
}

impl Entry {
    fn snapshot(&mut self) -> Held {
        let session = self.held.info.session.as_mut();
        let offers = session.map(|s| (take(&mut s.models), take(&mut s.commands)));
        let mut held = self.held.clone();
        let usage = held.info.session.as_mut().and_then(|s| s.usage.as_mut());
        shed_host::older::zero(usage);
        if let (Some(s), Some(offers)) = (&mut self.held.info.session, offers) {
            (s.models, s.commands) = offers;
        }
        held
    }
}

impl Registry {
    pub(in crate::registry) fn state_file(&mut self) -> StateFile {
        StateFile {
            version: FILE_VERSION,
            seq: self.log.events.seq(),
            terminals: self.entries.values_mut().map(Entry::snapshot).collect(),
            handover: self.handed.clone(),
        }
    }

    pub(crate) fn saved<T>(&mut self, value: T) -> T {
        self.log.saver.changed(true);
        value
    }

    pub(in crate::registry) fn save_now(&mut self) -> io::Result<()> {
        self.log.saver.changes += 1;
        let file = self.state_file();
        let saver = &self.log.saver;
        write_newer(&saver.file, saver.changes, &self.path, &file)
    }

    pub(crate) fn close(&mut self) -> impl Future<Output = ()> + Send + use<> {
        self.log.saver.closing = true;
        self.log.saver.changed(true);
        self.log.saver.flushed()
    }

    pub(crate) fn stop_saving(&self) {
        let last = self.log.saver.file.lock();
        *last.unwrap_or_else(PoisonError::into_inner) = u64::MAX;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::registry::tests::{dir, saved, sleeper};
    use crate::registry::*;

    use shed_proto::{Reported, StateParams};

    use std::fs;

    use std::path::Path;
    use std::sync::{Arc, Mutex};
    use std::time::Duration;

    #[tokio::test]
    async fn bug_899_a_save_begun_before_a_handover_never_replaces_the_state_it_leaves() {
        let path = dir("handover-save").join("state.json");
        let mut reg = Registry::load(&path, Path::new("shed.sock"), Vec::new()).unwrap();
        let term = sleeper(&mut reg, "sh");
        let (begun, older) = (reg.log.saver.changes, reg.state_file());
        let (frozen, left, _) = reg.freeze();
        left.unwrap();
        let handed = saved(&path);
        assert!(handed["handover"].is_object(), "{handed}");
        let last = Arc::clone(&reg.log.saver.file);
        write_newer(&last, begun, &path, &older).unwrap();
        assert_eq!(saved(&path), handed, "the older state is dropped");
        reg.thaw(frozen);
        let (now, newer) = (reg.log.saver.changes, reg.state_file());
        write_newer(&last, now, &path, &newer).unwrap();
        assert!(saved(&path)["handover"].is_null(), "a later one is kept");
        drop(term);
        let term = Arc::clone(reg.live("sh").unwrap());
        term.kill(GRACE).unwrap();
    }

    #[tokio::test(start_paused = true)]
    async fn a_thousand_changes_in_a_second_write_at_most_three_times_and_end_on_disk() {
        let path = dir("burst").join("state.json");
        let registry = Arc::new(Mutex::new(
            Registry::load(&path, Path::new("shed.sock"), Vec::new()).unwrap(),
        ));
        tokio::spawn(keep_saved(Arc::clone(&registry)));
        let term = sleeper(&mut crate::lock(&registry), "busy");
        let flushed = crate::lock(&registry).log.saver.flushed();
        flushed.await;
        let stamp = || {
            let meta = fs::metadata(&path).unwrap();
            (meta.modified().unwrap(), fs::read(&path).unwrap())
        };
        let (mut last, mut writes) = (stamp(), 0);
        for n in 0..1000 {
            let report = Reported {
                state: (if n % 2 == 0 { "working" } else { "blocked" }).to_owned(),
                note: Some(format!("change {n}")),
                ..Reported::default()
            };
            let name = "busy".to_owned();
            crate::lock(&registry)
                .state(StateParams { name, report })
                .unwrap();
            tokio::time::sleep(Duration::from_millis(1)).await;
            if stamp() != last {
                (last, writes) = (stamp(), writes + 1);
            }
        }
        tokio::time::sleep(SAVE_EVERY).await;
        if stamp() != last {
            writes += 1;
        }
        assert!((1..=3).contains(&writes), "{writes} writes");
        let file = saved(&path);
        let busy = &file["terminals"][0];
        assert_eq!(busy["reported"]["note"], "change 999");
        assert_eq!(busy["reported"]["state"], "blocked");
        term.kill(GRACE).unwrap();
    }

    #[test]
    fn seventy_acp_terminals_save_under_300_kb_without_commands_or_models() {
        let path = dir("acp-size").join("state.json");
        let commands: Vec<_> = (0..100)
            .map(|n| [format!("command-{n}"), "d".repeat(170), "hint".to_owned()])
            .collect();
        let models = vec![["model-id".to_owned(), "Model".to_owned()]; 20];
        let terminals: Vec<_> = (0..70)
            .map(|n| {
                serde_json::json!({
                    "name": format!("acp{n}"), "labels": {"issue": "7"}, "cwd": "/home/user",
                    "cmd": ["shed", "acp-bridge"], "keep": false, "state": "exited", "exit": 0,
                    "pid": null, "acp": "agent",
                    "session": {"id": format!("s{n}"), "model": "model-id", "models": models, "commands": commands},
                })
            })
            .collect();
        let old = serde_json::json!({"version": 1, "terminals": terminals});
        fs::write(&path, serde_json::to_vec_pretty(&old).unwrap()).unwrap();
        assert!(fs::metadata(&path).unwrap().len() > 1_000_000);
        let registry = Registry::load(&path, Path::new("shed.sock"), Vec::new()).unwrap();
        assert!(fs::metadata(&path).unwrap().len() < 300_000);
        let file = saved(&path);
        let acp69 = file["terminals"]
            .as_array()
            .unwrap()
            .iter()
            .find(|t| t["name"] == "acp69");
        let session = &acp69.unwrap()["session"];
        assert_eq!(
            *session,
            serde_json::json!({"id": "s69", "model": "model-id"})
        );
        let live = registry.get("acp69").unwrap().session.unwrap();
        assert_eq!(live.commands.len(), 100);
    }
}
