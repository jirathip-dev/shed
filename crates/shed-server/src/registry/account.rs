use super::{Change, Registry, exit::exit_code, io::to_children, io::told, log::Held, redact};
use crate::input::Input;
use shed_accounts::keys::Keys;
use shed_accounts::signers::Signers;
use shed_accounts::store::DEFAULT;
use shed_core::runner::ExitStatus;
use shed_core::{Report, Terminal};
use shed_host::cloud::{Closed, split_kept, with_kept};
use shed_proto::flow::Life;
use shed_proto::{EventKind, Provider, Reported, RpcError, TerminalInfo};
use std::path::Path;
use std::sync::Arc;

const REFUSED: &str = "the provider keeps refusing this lane's calls: ";

impl Registry {
    pub(crate) fn use_account(&mut self, provider: &Provider, to: &str) -> Vec<(String, Moving)> {
        let account = shed_proto::Input::Account(to.to_owned());
        let (keys, store) = (Keys::beside(&self.path), self.store());
        let mut told = Vec::new();
        for entry in self.entries.values_mut() {
            let info = &entry.info;
            let lane = info.acp.as_deref() == Some(provider.id.as_str());
            let on = info.account.clone().unwrap_or_else(|| DEFAULT.to_owned());
            let why = match &entry.term {
                _ if !info.live() || !lane => continue,
                Some(term) if crate::cloud::on_vm(info) && on != to && info.auto => {
                    let moved = crate::proxy::named(&store, provider, to).map_err(|e| e.message);
                    let input = moved.map(|()| {
                        let go_on = go_on(info, term);
                        keys.repoint(&info.name, to);
                        go_on
                    });
                    let (name, ok) = (info.name.clone(), input.is_ok());
                    told.push((name, input));
                    if ok {
                        self.log
                            .append(entry, Change::Emit(moved_to(&on, to, "owner"), false));
                    }
                    continue;
                }
                _ if provider.session_files.is_empty() && !crate::cloud::on_vm(info) => {
                    "no session files to copy".to_owned()
                }
                _ if on == to => format!("already on {to}"),
                _ if (on != DEFAULT || crate::cloud::on_vm(info)) && !info.auto => {
                    format!("on named account {on}")
                }
                None => continue,
                Some(term) => {
                    let input = Input::framed(term, &account);
                    told.push((info.name.clone(), Ok(Some(input))));
                    self.log.set(entry, |held| held.info.auto = true);
                    continue;
                }
            };
            told.push((info.name.clone(), Err(why)));
        }
        told
    }

    pub(crate) fn killed(
        &mut self,
        was: TerminalInfo,
        term: &Arc<Terminal>,
        status: ExitStatus,
    ) -> TerminalInfo {
        self.ended(&was.name, term, status);
        if let Ok(now) = self.run_of(&was.name, Some(&was.id)) {
            return self.saved(now);
        }
        let (reported, records) = told(term);
        redact(TerminalInfo {
            flow: crate::flows::placed(Life::Gone, shed_core::clock::unix_now()),
            exit: exit_code(status),
            pid: None,
            resources: None,
            reported,
            records,
            ..was
        })
    }

    pub(crate) fn left_behind(&mut self, mut info: TerminalInfo, closed: Closed) -> TerminalInfo {
        let entry = self.entries.get_mut(&info.name);
        let Some(entry) = entry.filter(|e| e.info.id == info.id) else {
            info.reported = crate::cloud::last(info.reported.take(), closed);
            info.cloud = crate::cloud::ended(&info, &self.path).or(info.cloud);
            return info;
        };
        let was = entry.info.reported.clone();
        let last = crate::cloud::last(was.clone(), closed);
        if last != was {
            if let (Some(term), Some(last)) = (&entry.term, last.clone()) {
                term.set_report(to_report(last));
            }
            let reported = Change::Reported(last, entry.info.records.clone());
            self.log.append(entry, reported);
        }
        self.log.append(entry, Change::VmEnded);
        let now = entry.view();
        self.saved(now)
    }

    pub(crate) fn refused(&mut self, run: &str, why: Option<&str>) {
        if self.refresh().is_err() {
            return;
        }
        let ours = |i: &&TerminalInfo| i.id == run && i.live();
        let mut lanes = self.entries.values().map(|e| &e.info);
        let Some((name, was)) = lanes
            .find(ours)
            .and_then(|i| Some((i.name.clone(), i.reported.clone()?)))
        else {
            return;
        };
        let (own, kept) = split_kept(was.note.as_deref());
        let told = own.is_some_and(|n| n.starts_with(REFUSED));
        let note = why.map(|why| format!("{REFUSED}{why}"));
        if was.state != "working" || note.as_deref() == own || (note.is_none() && !told) {
            return;
        }
        let note = with_kept(note, kept);
        self.report(&name, Reported { note, ..was }).ok();
    }

    pub(super) fn report(
        &mut self,
        name: &str,
        report: Reported,
    ) -> Result<TerminalInfo, RpcError> {
        let term = Arc::clone(self.live(name)?);
        term.set_report(to_report(report));
        if let Some(entry) = self.entries.get_mut(name) {
            self.log.hear(entry, &term);
        }
        let told = self.get(name);
        self.deliver(Vec::new());
        told
    }

    pub(crate) fn login_began(&mut self, terminal: &str, file_at: Option<u64>) {
        if let Some(entry) = self.entries.get_mut(terminal) {
            self.log.set(entry, |held| held.file_at = file_at);
        }
    }

    pub(crate) fn login_file_at(&self, terminal: &str) -> Option<u64> {
        self.entries.get(terminal)?.file_at
    }

    pub(crate) fn account_id(&self, terminal: &str) -> Option<String> {
        On::of(self.entries.get(terminal)?)?.id(&self.path)
    }

    pub(crate) fn account_moved(&mut self, name: &str, was: &str, to: &str) -> bool {
        let Some(entry) = self.entries.get_mut(name) else {
            return false;
        };
        self.log
            .append(entry, Change::Emit(moved_to(was, to, "limit"), false));
        true
    }
}

pub(crate) struct On {
    pub(super) acp: String,
    pub(super) name: String,
    id: Option<String>,
    key: Option<String>,
}

impl On {
    pub(super) fn of(held: &Held) -> Option<Self> {
        let info = &held.info;
        let cloud = info.cloud.as_ref().filter(|_| crate::cloud::on_vm(info));
        Some(Self {
            acp: info.acp.clone()?,
            name: (info.account.clone()).unwrap_or_else(|| DEFAULT.to_owned()),
            id: held.account_id.clone(),
            key: cloud.and_then(|c| c.key_id.clone()),
        })
    }

    pub(super) fn id(&self, state: &Path) -> Option<String> {
        match &self.key {
            Some(key) => Signers::beside(state).of(key),
            None => self.id.clone(),
        }
    }
}

pub(crate) type Moving = Result<Option<Input>, String>;

pub(super) fn to_report(r: Reported) -> Report {
    Report {
        state: r.state,
        note: r.note,
        kind: r.kind,
        children: to_children(r.children),
        ..Report::default()
    }
}

pub(super) fn still_refused(was: Option<Report>, now: Reported) -> Reported {
    let was = was.filter(|w| w.state == "working" && now.state == "working");
    let was = was.and_then(|w| w.note);
    let (own, _) = split_kept(was.as_deref());
    match own.filter(|n| n.starts_with(REFUSED)) {
        Some(own) => Reported {
            note: with_kept(Some(own.to_owned()), split_kept(now.note.as_deref()).1),
            ..now
        },
        None => now,
    }
}

pub(crate) fn moved_to(was: &str, to: &str, why: &str) -> EventKind {
    EventKind::Account {
        account: to.to_owned(),
        account_id: None,
        was: Some(was.to_owned()),
        why: why.to_owned(),
    }
}

fn go_on(info: &TerminalInfo, term: &Arc<Terminal>) -> Option<Input> {
    let limited = info.reported.as_ref().map(|r| r.state.as_str()) == Some("rate-limited");
    let prompt = shed_proto::Input::Prompt(crate::lane::GO_ON.to_owned());
    limited.then(|| Input::framed(term, &prompt))
}

#[cfg(test)]
mod tests {
    use std::path::Path;
    use std::sync::Arc;

    use crate::registry::exit::exit_code;
    use crate::registry::tests::{dir, sleeper};
    use crate::registry::{GRACE, Registry};
    use shed_core::Report;
    use shed_host::cloud::Closed;
    use shed_proto::flow::Life;

    #[test]
    fn a_login_s_file_time_outlives_a_restart_of_the_server() {
        let path = dir("login-file-at").join("state.json");
        let load = || Registry::load(&path, Path::new("shed.sock"), Vec::new()).unwrap();
        let mut reg = load();
        let term = sleeper(&mut reg, "login");
        assert_eq!(reg.login_file_at("login"), None);
        reg.login_began("login", Some(5));
        reg.save_now().unwrap();
        assert_eq!(load().login_file_at("login"), Some(5));
        assert_eq!(reg.login_file_at("other"), None);
        term.kill(GRACE).unwrap();
    }

    #[tokio::test]
    async fn a_kill_answers_for_its_own_run_after_another_took_the_name() {
        let path = dir("kill-replaced").join("state.json");
        let mut reg = Registry::load(&path, Path::new("shed.sock"), Vec::new()).unwrap();
        let run = |reg: &mut Registry, id: &str| {
            let p = serde_json::json!({"name": "t1", "id": id, "replace": true, "cwd": "/", "cmd": ["sleep", "100"]});
            reg.run(serde_json::from_value(p).unwrap(), "test").unwrap();
            Arc::clone(reg.live("t1").unwrap())
        };
        let term = run(&mut reg, "one");
        term.set_report(Report {
            state: "done".to_owned(),
            ..Report::default()
        });
        reg.kill("t1").unwrap();
        let was = reg.run_of("t1", Some("one")).unwrap();
        let status = term.kill(GRACE).unwrap();
        reg.refresh().unwrap();
        let second = run(&mut reg, "two");
        let info = reg.killed(was, &term, status);
        assert_eq!(
            (info.id.as_str(), info.flow.state, info.pid, info.exit),
            ("one", Life::Gone, None, exit_code(status))
        );
        assert_eq!(info.reported.as_ref().unwrap().state, "done");
        let info = reg.left_behind(info, Closed::failed("it stays up".to_owned()));
        let last = info.reported.unwrap();
        assert_eq!(
            (info.id.as_str(), last.state.as_str(), last.note.as_deref()),
            ("one", "error", Some("it stays up"))
        );
        let now = reg.get("t1").unwrap();
        assert_eq!(
            (now.id.as_str(), now.flow.state, now.exit, now.reported),
            ("two", Life::Running, None, None)
        );
        assert!(reg.run_of("t1", Some("one")).is_err());
        second.kill(GRACE).unwrap();
    }
}
