use super::{Change, Registry};
use crate::input::Input;
use shed_accounts::Store;
use shed_accounts::keys::Keys;
use shed_accounts::store::DEFAULT;
use shed_core::{Report, Terminal};
use shed_proto::{EventKind, Provider, Reported, RpcError, StateParams, TerminalInfo};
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
        note: String,
    ) -> Result<TerminalInfo, RpcError> {
        if let Some(entry) = self.entries.get_mut(name) {
            let lost = crate::cloud::lost(note);
            if let Some(term) = &entry.term {
                term.set_report(Report {
                    state: lost.state.clone(),
                    note: lost.note.clone(),
                    ..Report::default()
                });
            }
            let reported = Change::Reported(Some(lost), entry.info.records.clone());
            self.log.append(entry, reported);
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
        let told = was.note.as_ref().is_some_and(|n| n.starts_with(REFUSED));
        let note = why.map(|why| format!("{REFUSED}{why}"));
        if was.state != "working" || note == was.note || (note.is_none() && !told) {
            return;
        }
        let report = Reported { note, ..was };
        self.state(StateParams { name, report }).ok();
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
