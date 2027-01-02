use super::Entry;
use crate::registry::{Registry, handover::Handed};
use serde::{Deserialize, Serialize};
use shed_proto::TerminalInfo;
use std::cell::Cell;
use std::collections::BTreeMap;
use std::fs;
use std::io::{self, Write};
use std::mem::take;
use std::path::Path;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;
use tokio::sync::Notify;

pub(in crate::registry) const FILE_VERSION: u32 = 2;

const SAVE_EVERY: Duration = Duration::from_millis(500);
const SAVE_TRIES: u32 = 3;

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
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub(in crate::registry) owed: Vec<(String, String)>,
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
struct Written {
    upto: u64,
    failed: u64,
    why: String,
}

#[derive(Default)]
pub(crate) struct Saver {
    dirty: Arc<Notify>,
    urgent: Arc<Notify>,
    changes: u64,
    wanted: u64,
    owed: BTreeMap<String, u64>,
    closing: bool,
    written: tokio::sync::watch::Sender<Written>,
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

    fn owe(&mut self, terminal: &str) {
        self.changed(true);
        self.owed.insert(terminal.to_owned(), self.changes);
    }

    pub(crate) fn flushed(&self) -> impl Future<Output = Result<(), String>> + Send + use<> {
        self.flushed_to(self.wanted)
    }

    pub(crate) fn flushed_to(
        &self,
        wanted: u64,
    ) -> impl Future<Output = Result<(), String>> + Send + use<> {
        let mut written = self.written.subscribe();
        async move {
            let told = written.wait_for(|w| w.upto.max(w.failed) >= wanted);
            match told.await {
                Ok(w) if w.upto >= wanted => Ok(()),
                Ok(w) => Err(w.why.clone()),
                Err(_) => Err("the server ended first".to_owned()),
            }
        }
    }

    fn landed(&mut self, generation: u64) {
        self.owed.retain(|_, change| *change > generation);
        self.written.send_modify(|w| w.upto = generation);
    }

    fn gave_up(&self, generation: u64, why: &io::Error) {
        self.written.send_modify(|w| {
            (w.failed, w.why) = (generation, why.to_string());
        });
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
    let (dirty, urgent, due) = {
        let log = &crate::lock(&registry).log;
        let saver = &log.saver;
        let (dirty, urgent) = (Arc::clone(&saver.dirty), Arc::clone(&saver.urgent));
        (dirty, urgent, log.events.due())
    };
    let (mut far, mut tries) = (false, 0);
    loop {
        if !far {
            tokio::select! {
                () = dirty.notified() => {}
                () = due.notified() => far = true,
            }
        }
        let (path, file, generation, closing, turn) = {
            let mut reg = crate::lock(&registry);
            reg.log.saver.changes += u64::from(std::mem::take(&mut far));
            let saver = &reg.log.saver;
            let (changes, closing) = (saver.changes, saver.closing);
            let turn = Arc::clone(&saver.file);
            if changes == saver.written.borrow().upto && !closing {
                continue;
            }
            (reg.path.clone(), reg.state_file(), changes, closing, turn)
        };
        let seq = file.seq;
        let write = move || write_newer(&turn, generation, &path, &file);
        let done = tokio::task::spawn_blocking(write).await;
        let done = done.map_err(io::Error::from).flatten();
        tries = if done.is_ok() { 0 } else { tries + 1 };
        {
            let log = &mut crate::lock(&registry).log;
            match &done {
                Ok(()) => {
                    log.events.saved(seq);
                    log.saver.landed(generation);
                }
                Err(why) => {
                    if tries >= SAVE_TRIES {
                        log.saver.gave_up(generation, why);
                    }
                    log.saver.changed(false);
                }
            }
        }
        if closing && (tries == 0 || tries >= SAVE_TRIES) {
            return;
        }
        if tries > 0 {
            shed_core::clock::rest(SAVE_EVERY).await;
            continue;
        }
        tokio::select! {
            () = shed_core::clock::rest(SAVE_EVERY) => {}
            () = urgent.notified() => {}
            () = due.notified() => far = true,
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
    let tmp = path.with_extension("json.tmp");
    let mut w = io::BufWriter::new(shed_host::files::create(&tmp, false)?);
    serde_json::to_writer(&mut w, file)?;
    w.write_all(b"\n")?;
    w.flush()?;
    shed_core::host::settle(&w.into_inner()?)?;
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
            seq: self.log.events.saving(),
            terminals: self.entries.values_mut().map(Entry::snapshot).collect(),
            handover: self.handed.clone(),
        }
    }

    pub(crate) fn saved(&mut self, info: TerminalInfo) -> TerminalInfo {
        self.log.saver.owe(&info.name);
        info
    }

    pub(crate) fn repeated(&mut self, terminal: &str) {
        if self.log.saver.owed.contains_key(terminal) {
            self.log.saver.owe(terminal);
        }
    }

    pub(in crate::registry) fn save_now(&mut self) -> io::Result<()> {
        self.log.saver.changes += 1;
        let file = self.state_file();
        let saver = &self.log.saver;
        write_newer(&saver.file, saver.changes, &self.path, &file)?;
        self.log.events.saved(file.seq);
        Ok(())
    }

    pub(crate) fn close(&mut self) -> impl Future<Output = Result<(), String>> + Send + use<> {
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

    use std::path::{Path, PathBuf};
    use std::sync::{Arc, Mutex};
    use std::time::Duration;
    use tokio::task::JoinHandle;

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
        flushed.await.unwrap();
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

    #[tokio::test(start_paused = true)]
    async fn bug_905_a_client_of_a_killed_server_always_starts_over_with_every_new_event() {
        use shed_proto::{Event, EventKind, EventsParams};
        for (row, local, linked) in [
            ("unsaved", false, 10),
            ("saved", true, 10),
            ("busy", true, 5_000),
            ("blocked", true, 20_000),
        ] {
            let path = dir(&format!("killed-{row}")).join("state.json");
            let load = || Registry::load(&path, Path::new("shed.sock"), Vec::new()).unwrap();
            let push = |reg: &mut Registry| {
                let event = Event {
                    seq: 0,
                    name: "far/lane".to_owned(),
                    labels: std::collections::BTreeMap::new(),
                    parent: None,
                    kind: EventKind::Started,
                    replay: false,
                };
                reg.log.events.push(event, true);
            };
            let registry = Arc::new(Mutex::new(load()));
            let saving = tokio::spawn(keep_saved(Arc::clone(&registry)));
            if local {
                let term = sleeper(&mut crate::lock(&registry), "sh");
                let flushed = crate::lock(&registry).log.saver.flushed();
                flushed.await.unwrap();
                term.kill(GRACE).unwrap();
            }
            if row == "blocked" {
                fs::create_dir(path.with_extension("json.tmp")).unwrap();
            }
            for n in 1..=linked {
                push(&mut crate::lock(&registry));
                if n % 500 == 0 && row == "busy" {
                    shed_core::clock::rest(SAVE_EVERY).await;
                }
            }
            saving.abort();
            assert!(saving.await.unwrap_err().is_cancelled());
            fs::remove_dir(path.with_extension("json.tmp")).ok();
            let since = Some(crate::lock(&registry).log.events.seq());
            assert!(since >= Some(linked), "{row}: each one is sent");
            let mut next = load();
            for _ in 0..3 {
                push(&mut next);
            }
            let last = next.log.events.seq();
            let mut client = next.log.events.subscribe(EventsParams {
                since,
                ..EventsParams::default()
            });
            let resumed = client.missed().expect(row);
            let seqs: Vec<u64> = client.events().iter().map(|e| e.seq).collect();
            let every: Vec<u64> = (resumed + 1..=last).collect();
            assert_eq!(seqs, every, "{row}");
            assert!(since < Some(resumed) && seqs.len() >= 3, "{row}: {seqs:?}");
        }
    }

    fn blocked(name: &str) -> (PathBuf, PathBuf, crate::Shared, JoinHandle<()>) {
        let path = dir(name).join("state.json");
        let registry = Registry::load(&path, Path::new("shed.sock"), Vec::new()).unwrap();
        let registry = Arc::new(Mutex::new(registry));
        let saving = tokio::spawn(keep_saved(Arc::clone(&registry)));
        let block = path.with_extension("json.tmp");
        fs::create_dir(&block).unwrap();
        (path, block, registry, saving)
    }

    fn kept(path: &Path) -> Vec<String> {
        let names = saved(path)["terminals"].as_array().unwrap().clone();
        let name = |t: &serde_json::Value| t["name"].as_str().unwrap().to_owned();
        names.iter().map(name).collect()
    }

    #[tokio::test(start_paused = true)]
    async fn a_change_whose_write_fails_is_never_told_as_saved_and_a_later_try_saves_it() {
        let (path, block, registry, _saving) = blocked("save-fails");
        let term = sleeper(&mut crate::lock(&registry), "sh");
        let begun = shed_core::clock::tokio_now();
        let flushed = crate::lock(&registry).log.saver.flushed();
        let why = flushed.await.unwrap_err();
        assert!(why.contains("directory"), "{why}");
        assert_eq!(begun.elapsed(), SAVE_EVERY * (SAVE_TRIES - 1));
        assert!(kept(&path).is_empty(), "a crash now loses it");
        fs::remove_dir(&block).unwrap();
        let landed = async {
            while kept(&path).is_empty() {
                shed_core::clock::rest(SAVE_EVERY).await;
            }
        };
        let landed = tokio::time::timeout(SAVE_EVERY * 4, landed).await;
        landed.expect("tried again without another change");
        let flushed = crate::lock(&registry).log.saver.flushed();
        assert_eq!(flushed.await, Ok(()));
        term.kill(GRACE).unwrap();
    }

    #[tokio::test(start_paused = true)]
    async fn a_close_waits_for_a_write_that_lands_and_says_when_none_does() {
        for lands in [true, false] {
            let (path, block, registry, saving) = blocked(&format!("close-{lands}"));
            let term = sleeper(&mut crate::lock(&registry), "sh");
            let closed = crate::lock(&registry).close();
            let frees = async {
                shed_core::clock::rest(SAVE_EVERY / 2).await;
                if lands {
                    fs::remove_dir(&block).unwrap();
                }
            };
            let (closed, ()) = tokio::join!(closed, frees);
            assert_eq!(closed.is_ok(), lands, "{closed:?}");
            assert_eq!(kept(&path).len(), usize::from(lands));
            saving.await.unwrap();
            term.kill(GRACE).unwrap();
        }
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
