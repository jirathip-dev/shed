use super::log::{Held, StateFile, write_state};
use super::{
    Change, Entry, GRACE, Registry, handover::picked_up, io::to_children, run::size, run::spawn,
};
use crate::events::RING;
use shed_core::{History, Report, Terminal};
use shed_proto::flow::Life;
use shed_proto::flow::terminal::{Action, Fact};
use shed_proto::{Reported, TerminalInfo};
use std::collections::BTreeMap;
use std::fs;
use std::io;
use std::os::fd::OwnedFd;
use std::os::unix::net::UnixStream;
use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, UNIX_EPOCH};

pub(super) fn history(state: &Path, name: &str) -> History {
    History {
        log: Some(state.with_file_name("history").join(format!("{name}.log"))),
        ..History::default()
    }
}

pub(super) fn adopt(socket: &Path, state: &Path, info: &TerminalInfo) -> Option<Terminal> {
    let lent = crate::lane::pty_socket(socket, &info.name);
    let taken = UnixStream::connect(&lent).and_then(|bridge| borrow(&bridge));
    let Ok((Some(master), said)) = taken.map(|(fds, said)| (fds.into_iter().next(), said)) else {
        fs::remove_file(lent).ok();
        return None;
    };
    let term = Terminal::adopt(master, info.pid?, &history(state, &info.name), None).ok()?;
    term.set_idle_after(info.idle_after.map(Duration::from_secs));
    if let Ok(Some(r)) = serde_json::from_slice::<Option<Reported>>(&said) {
        term.set_report(Report {
            state: r.state,
            note: r.note,
            children: to_children(r.children),
            ..Report::default()
        });
    }
    Some(term)
}

fn borrow(bridge: &UnixStream) -> io::Result<(Vec<OwnedFd>, Vec<u8>)> {
    bridge.set_read_timeout(Some(GRACE)).ok();
    let (fds, mut said) = crate::handover::take_over(bridge, 4096)?;
    io::Read::read_to_end(&mut &*bridge, &mut said).ok();
    Ok((fds, said))
}

fn this_boot(state: &Path) -> bool {
    let dir = state.parent().unwrap_or(Path::new("."));
    let sample = crate::stats::system(dir);
    let booted = sample.at.saturating_sub(sample.uptime_s);
    let saved = fs::metadata(state).and_then(|m| m.modified());
    let saved = saved.ok().and_then(|t| t.duration_since(UNIX_EPOCH).ok());
    sample.uptime_s == 0 || saved.is_some_and(|t| t.as_secs() >= booted)
}

fn read(path: &Path) -> io::Result<StateFile> {
    match fs::read(path) {
        Ok(bytes) => Ok(serde_json::from_slice(&bytes)?),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(StateFile::default()),
        Err(e) => Err(e),
    }
}

fn revived(mut held: Held, now: u64, this_boot: bool) -> Held {
    if held.info.flow.state == Life::Free {
        let running = held.state.take().as_deref() == Some("running");
        held.info.flow =
            crate::flows::placed(if running { Life::Running } else { Life::Gone }, now);
    }
    let ours = |p: &i32| u32::try_from(*p).ok() != Some(shed_core::runner::pid());
    let leader = held.leader.or(held.info.pid);
    held.leader = leader.filter(|_| this_boot).filter(ours);
    held
}

fn drop_stray_histories(state: &Path, entries: &BTreeMap<String, Entry>) {
    for file in fs::read_dir(state.with_file_name("history"))
        .into_iter()
        .flatten()
    {
        let Ok(file) = file else { continue };
        let stem = file
            .path()
            .file_stem()
            .map(|s| s.to_string_lossy().into_owned());
        if stem.is_some_and(|s| !entries.contains_key(&s)) {
            fs::remove_file(file.path()).ok();
        }
    }
}

impl Registry {
    pub(crate) fn readable(path: &Path) -> io::Result<()> {
        serde_json::from_slice::<StateFile>(&fs::read(path)?)?;
        Ok(())
    }

    pub(crate) fn load(path: &Path, socket: &Path, masters: Vec<OwnedFd>) -> io::Result<Self> {
        let file = read(path)?;
        let handed = (file.handover.clone()).filter(|h| h.format == crate::handover::FORMAT);
        let mut adopted = picked_up(path, socket, &file, handed.as_ref(), masters);
        let mut registry = Self::new(path, socket);
        let unsaved = if file.seq == 0 { 0 } else { RING };
        let past = file.seq.saturating_add(unsaved);
        let seq = handed.as_ref().map_or(past, |h| h.seq);
        registry.log.events.resume(seq);
        let (now, this_boot) = (shed_core::clock::unix_now(), this_boot(path));
        for held in file.terminals {
            let mut held = revived(held, now, this_boot);
            if held.info.id.is_empty() {
                held.info.id = registry.run_id(None);
            }
            let (name, term) = (held.info.name.clone(), adopted.remove(&held.info.name));
            let entry = Entry::new(held, term.map(Arc::new), &registry.life);
            registry.entries.insert(name, entry);
        }
        let lost = registry
            .entries
            .values()
            .filter(|e| e.live() && e.term.is_none());
        let lost: Vec<(String, bool)> = lost.map(|e| (e.info.name.clone(), e.info.keep)).collect();
        for (name, keep) in lost {
            registry.lost(&name);
            if keep {
                registry.reshell(&name);
            }
        }
        drop_stray_histories(path, &registry.entries);
        write_state(path, &registry.state_file())?;
        Ok(registry)
    }

    fn reshell(&mut self, name: &str) {
        let shell = crate::config::var("SHELL").unwrap_or_else(|| "/bin/sh".to_owned());
        let Some(entry) = self.entries.get(name) else {
            return;
        };
        let (cmd, info) = (vec![shell], &entry.info);
        let env = [("SHED".to_owned(), info.name.clone())];
        let history = history(&self.path, name);
        let size = size(None, None);
        let Ok(term) = spawn(size, &cmd, &info.cwd, info.idle_after, &history, &env, None) else {
            return;
        };
        if self.fact(name, Fact::Replace) != Ok(Some(Action::Restart)) {
            return;
        }
        let id = self.run_id(None);
        let Some(entry) = self.entries.get_mut(name) else {
            return;
        };
        self.log
            .append(entry, Change::Shell(Arc::new(term), cmd, id));
        self.fact(name, Fact::Ready).ok();
    }
}

#[cfg(test)]
mod bridge_tests;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::registry::tests::{dir, sleeper};

    use crate::lane::sessions;

    use shed_proto::{EventKind, EventsParams, LsParams, Sample, SessionRecord, StateParams};

    use std::fs;
    use std::path::Path;

    #[test]
    fn state_files_of_every_past_release_load() {
        let terminal = |name: &str, extra: &str| {
            format!(
                r#"{{"name":"{name}","labels":{{"issue":"7"}},"cwd":"/home/user","cmd":["make"],"keep":false,"state":"exited","exit":0,"pid":null{extra}}}"#
            )
        };
        let terminals = [
            terminal("m1", ""),
            terminal(
                "m2",
                r#","reported":{"state":"done","note":"ok"},"idle_after":30"#,
            ),
            terminal("m2c", r#","acp":"agent-acp""#),
            terminal(
                "osc",
                r#","reported":{"state":"blocked","state_source":"jan-osc9999"}"#,
            ),
            terminal(
                "next",
                r#","retired_key":true,"reported":{"state":"done","color":"red"}"#,
            ),
        ];
        let path = dir("releases").join("state.json");
        let file = format!(
            r#"{{"version":2,"future":[],"terminals":[{}]}}"#,
            terminals.join(",")
        );
        fs::write(&path, file).unwrap();
        let registry = Registry::load(&path, Path::new("shed.sock"), Vec::new()).unwrap();
        let names: Vec<String> = registry
            .ls(&LsParams::default())
            .into_iter()
            .map(|t| t.name)
            .collect();
        assert_eq!(names, ["m1", "m2", "m2c", "next", "osc"]);
        assert_eq!(registry.get("m2").unwrap().idle_after, Some(30));
        assert_eq!(
            registry.get("m2c").unwrap().acp.as_deref(),
            Some("agent-acp")
        );
        let osc = registry.get("osc").unwrap().reported.unwrap();
        assert_eq!(osc.state_source.as_deref(), Some("jan-osc9999"));
    }

    #[test]
    fn a_reload_replays_every_change_and_the_log_goes_on_past_its_seq() {
        let path = dir("replay").join("state.json");
        let load = || Registry::load(&path, Path::new("shed.sock"), Vec::new()).unwrap();
        let mut registry = load();
        let term = sleeper(&mut registry, "lane");
        registry.set_labels("lane", &["issue=858".into()]).unwrap();
        let report = Reported {
            state: "done".into(),
            note: Some("ok".into()),
            ..Reported::default()
        };
        let name = "lane".to_owned();
        registry.state(StateParams { name, report }).unwrap();
        registry.kill("lane").unwrap();
        let status = term.kill(GRACE).unwrap();
        registry.ended("lane", &term, status);
        let entry = registry.entries.get_mut("lane").unwrap();
        for change in [
            Change::Note("[shed] child exited 0".into()),
            Change::Spare("recipe".into()),
            Change::Auto,
            Change::Emit(EventKind::Mode { mode: "ask".into() }, false),
        ] {
            registry.log.append(entry, change);
        }
        let (all, seq) = (LsParams::default(), registry.log.events.seq());
        write_state(&path, &registry.state_file()).unwrap();
        let mut again = load();
        assert_eq!(again.ls(&all), registry.ls(&all));
        let (was, is) = (&registry.entries["lane"], &again.entries["lane"]);
        assert_eq!((&is.notes, &is.recipe), (&was.notes, &was.recipe));
        assert_eq!((is.notes.len(), is.info.auto), (1, true));
        let since = Some(seq);
        let mut seen = again.log.events.subscribe(EventsParams {
            since,
            ..EventsParams::default()
        });
        again.set_labels("lane", &["issue".into()]).unwrap();
        let seqs: Vec<u64> = seen.events().iter().map(|e| e.seq).collect();
        assert_eq!(seqs, [seq + RING + 1], "past any unsaved event");
    }

    #[test]
    fn a_version_1_file_is_read_once_and_kept_readable_by_the_release_before() {
        let path = dir("version-1").join("state.json");
        let old = r#"{"version":1,"terminals":[{"name":"old","labels":{},"cwd":"/","cmd":["make"],"keep":false,"state":"exited","exit":0,"pid":null}],"handover":{"format":1,"seq":41,"screens":[]}}"#;
        fs::write(&path, old).unwrap();
        let registry = Registry::load(&path, Path::new("shed.sock"), Vec::new()).unwrap();
        let file: serde_json::Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
        assert_eq!((&file["version"], &file["seq"]), (&2.into(), &41.into()));
        let kept: Vec<TerminalInfo> = serde_json::from_value(file["terminals"].clone()).unwrap();
        assert_eq!(kept, registry.ls(&LsParams::default()));
        assert_eq!(kept[0].flow.state, Life::Gone);
    }

    #[test]
    fn a_corrupt_state_file_is_refused_and_kept() {
        let path = dir("corrupt").join("state.json");
        fs::write(&path, "{\"version\":1,\"terminals\":[").unwrap();
        let e = Registry::load(&path, Path::new("shed.sock"), Vec::new())
            .err()
            .expect("refused");
        assert!(e.to_string().contains("EOF"), "{e}");
        assert_eq!(
            fs::read_to_string(&path).unwrap(),
            "{\"version\":1,\"terminals\":["
        );
    }

    #[test]
    fn leftovers_go_on_load_and_a_removed_terminal_leaves_nothing() {
        let root = dir("leftovers");
        let path = root.join("state.json");
        let file = r#"{"version":1,"terminals":[{"name":"kept.1","labels":{},"cwd":"/home/user","cmd":["make"],"keep":false,"state":"exited","exit":0,"pid":null,"acp":"fake","session":{"id":"s1"}}]}"#;
        fs::write(&path, file).unwrap();
        let files = [
            "history/kept.1.log",
            "sessions/s1.jsonl",
            "history/gone.log",
            "history/gone.log.tmp",
        ];
        for f in files {
            fs::create_dir_all(root.join(f).parent().unwrap()).unwrap();
            fs::write(root.join(f), "x").unwrap();
        }
        let exists = || files.map(|f| root.join(f).exists());
        let mut registry = Registry::load(&path, Path::new("shed.sock"), Vec::new()).unwrap();
        assert_eq!(exists(), [true, true, false, false]);
        registry.rm("kept.1").unwrap().1();
        assert_eq!(exists(), [false; 4]);
    }

    #[derive(serde::Deserialize)]
    struct Seed806 {
        keep_days: u64,
        old_day: String,
        kept_day: String,
        bogus_day: String,
    }

    #[test]
    fn the_stats_pass_ages_usage_days_and_returns_the_error_when_it_cannot_write() {
        let seed: Seed806 = toml::from_str(include_str!("../../tests/seeds/bug-806.toml")).unwrap();
        let root = dir("usage-age-fails");
        let (path, config) = (root.join("state.json"), root.join("config.toml"));
        let json = root.join("accounts/accounts.json");
        fs::create_dir_all(root.join("accounts")).unwrap();
        let usage = format!("[usage]\nkeep_days = {}\n", seed.keep_days);
        fs::write(&config, usage).unwrap();
        let file = |days: &[&String]| {
            let day = |d: &&String| ((*d).clone(), serde_json::json!({}));
            let daily: serde_json::Map<_, _> = days.iter().map(day).collect();
            serde_json::json!({"x/a": {"line": "", "daily": daily}}).to_string()
        };
        let days = [&seed.old_day, &seed.kept_day, &seed.bogus_day];
        fs::write(&json, file(&days)).unwrap();
        let mut registry = Registry::load(&path, Path::new("shed.sock"), Vec::new()).unwrap();
        registry.record(Sample::default(), config.clone())().unwrap();
        let aged: serde_json::Value =
            serde_json::from_str(&fs::read_to_string(&json).unwrap()).unwrap();
        let left: Vec<&String> = aged["x/a"]["daily"].as_object().unwrap().keys().collect();
        assert_eq!(left, [&seed.kept_day]);
        let old = file(&[&seed.old_day]);
        fs::write(&json, &old).unwrap();
        fs::create_dir_all(root.join("accounts/accounts.new")).unwrap();
        let err = registry.record(Sample::default(), config)().unwrap_err();
        assert!(err.message.contains("accounts.json"), "{err}");
        assert_eq!(fs::read_to_string(&json).unwrap(), old);
    }

    #[test]
    fn the_prune_pass_deletes_a_session_past_the_keep_time_and_leaves_a_younger_one() {
        let root = dir("sessions-prune");
        let path = root.join("state.json");
        let mut registry = Registry::load(&path, Path::new("shed.sock"), Vec::new()).unwrap();
        let now = shed_core::clock::unix_now();
        for (id, days) in [("old", 31), ("young", 29)] {
            let updated = now - days * 86_400;
            let record = SessionRecord {
                id: id.into(),
                updated,
                ..SessionRecord::default()
            };
            sessions::write(&path, &record).unwrap();
            fs::write(sessions::transcript(&path, id), "{}\n").unwrap();
        }
        registry.record(Sample::default(), root.join("config.toml"))().unwrap();
        let left: Vec<String> = sessions::list(&path)
            .unwrap()
            .into_iter()
            .map(|r| r.id)
            .collect();
        assert_eq!(left, ["young"]);
        assert!(!sessions::transcript(&path, "old").exists());
        assert!(sessions::transcript(&path, "young").exists());
    }

    #[test]
    fn a_gone_terminal_past_the_limit_expires_with_its_history_and_a_running_one_stays() {
        let root = dir("expire");
        let path = root.join("state.json");
        let now = shed_core::clock::unix_now();
        let terminal = |name: &str, at: u64| {
            format!(
                r#"{{"name":"{name}","labels":{{}},"cwd":"/","cmd":["make"],"keep":false,"state":"exited","flow":{{"state":"gone","since":{at},"row":"T26"}},"exit":0,"pid":null}}"#
            )
        };
        let file = format!(
            r#"{{"version":1,"terminals":[{},{}]}}"#,
            terminal("old", now - 86_401),
            terminal("new", now - 60)
        );
        fs::write(&path, file).unwrap();
        fs::create_dir_all(root.join("history")).unwrap();
        fs::write(root.join("history/old.log"), "x").unwrap();
        let mut registry = Registry::load(&path, Path::new("shed.sock"), Vec::new()).unwrap();
        let term = sleeper(&mut registry, "running");
        let names = |r: &Registry| -> Vec<String> {
            r.ls(&LsParams::default())
                .into_iter()
                .map(|t| t.name)
                .collect()
        };
        assert_eq!(names(&registry), ["new", "old", "running"]);
        for clear in registry.tick(now) {
            clear();
        }
        assert_eq!(names(&registry), ["new", "running"]);
        assert!(!root.join("history/old.log").exists());
        registry.tick(now + 86_400);
        assert_eq!(names(&registry), ["running"]);
        assert_eq!(registry.flow().fired.get("T34"), Some(&2));
        term.kill(GRACE).unwrap();
    }
}
