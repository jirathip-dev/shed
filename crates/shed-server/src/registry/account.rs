use super::{Change, Registry, io::to_children};
use crate::input::Input;
use shed_accounts::Store;
use shed_accounts::keys::Keys;
use shed_accounts::store::DEFAULT;
use shed_core::{Report, Terminal};
use shed_host::cloud::{Closed, split_kept, with_kept};
use shed_proto::{EventKind, Provider, Reported, RpcError, TerminalInfo};
use std::sync::Arc;

const REFUSED: &str = "the provider keeps refusing this lane's calls: ";

impl Registry {
    pub(crate) fn use_account(&mut self, provider: &Provider, to: &str) -> Vec<(String, Moving)> {
        let text = shed_proto::frame(&shed_proto::Input::Account(to.to_owned()));
        let (keys, store) = (Keys::beside(&self.path), Store::beside(&self.path));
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
                        self.log.append(entry, moved_to(&on, to, "owner"));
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
                    let input = Input::Now(Arc::clone(term), text.clone().into_bytes());
                    told.push((info.name.clone(), Ok(Some(input))));
                    self.log.append(entry, Change::Auto);
                    continue;
                }
            };
            told.push((info.name.clone(), Err(why)));
        }
        told
    }

    pub(crate) fn left_behind(
        &mut self,
        name: &str,
        closed: Closed,
    ) -> Result<TerminalInfo, RpcError> {
        if let Some(entry) = self.entries.get_mut(name) {
            let was = entry.info.reported.clone();
            let last = crate::cloud::last(was.clone(), closed);
            if last != was {
                if let (Some(term), Some(last)) = (&entry.term, last.clone()) {
                    term.set_report(to_report(last));
                }
                let reported = Change::Reported(last, entry.info.records.clone());
                self.log.append(entry, reported);
            }
        }
        self.saved_of(name)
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
        self.live(name)?.set_report(to_report(report));
        self.refresh()?;
        self.get(name)
    }

    pub(crate) fn login_began(&mut self, terminal: &str, file_at: Option<u64>) {
        if let Some(entry) = self.entries.get_mut(terminal) {
            self.log.append(entry, Change::FileAt(file_at));
        }
    }

    pub(crate) fn login_file_at(&self, terminal: &str) -> Option<u64> {
        self.entries.get(terminal)?.file_at
    }

    pub(crate) fn account_moved(&mut self, name: &str, was: &str, to: &str) -> bool {
        let Some(entry) = self.entries.get_mut(name) else {
            return false;
        };
        self.log.append(entry, moved_to(was, to, "limit"));
        true
    }
}

pub(crate) type Moving = Result<Option<Input>, String>;

fn to_report(r: Reported) -> Report {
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

fn moved_to(was: &str, to: &str, why: &str) -> Change {
    let kind = EventKind::Account {
        account: to.to_owned(),
        was: Some(was.to_owned()),
        why: why.to_owned(),
    };
    Change::Emit(kind, false)
}

fn go_on(info: &TerminalInfo, term: &Arc<Terminal>) -> Option<Input> {
    let limited = info.reported.as_ref().map(|r| r.state.as_str()) == Some("rate-limited");
    let text = shed_proto::frame(&shed_proto::Input::Prompt(crate::lane::GO_ON.to_owned()));
    limited.then(|| Input::Now(Arc::clone(term), text.into_bytes()))
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use crate::registry::tests::{dir, sleeper};
    use crate::registry::{GRACE, Registry};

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
}
