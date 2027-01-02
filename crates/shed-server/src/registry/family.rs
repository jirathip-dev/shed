use super::Registry;
use crate::input::Turn;
use shed_proto::TerminalInfo;
use std::sync::Arc;

pub(super) fn note(child: &TerminalInfo, what: &str) -> Option<(String, String)> {
    let parent = child.parent.as_ref().filter(|p| p.notify)?;
    Some((parent.name.clone(), format!("[shed] {} {what}", child.name)))
}

fn working(t: &TerminalInfo) -> bool {
    t.reported.as_ref().is_some_and(|r| r.state == "working")
}

impl Registry {
    pub(super) fn deliver(&mut self, mut notes: Vec<(String, String)>) {
        notes.retain(|n| !self.entries.values().any(|e| e.said(n)));
        let mut owed = Vec::new();
        for entry in self.entries.values_mut() {
            self.log.step_due(entry);
            if !entry.owed.is_empty() {
                self.log.set(entry, |held| owed.append(&mut held.owed));
            }
        }
        for (parent, note) in owed.into_iter().chain(notes) {
            if let Some(entry) = self.entries.get_mut(&parent) {
                self.log.set(entry, |held| held.notes.push(note));
            }
        }
        for entry in self.entries.values_mut() {
            let Some(term) = &entry.term else { continue };
            if entry.notes.is_empty() || !entry.live() || working(&entry.info) {
                continue;
            }
            let (term, notes) = (Arc::clone(term), entry.notes.clone());
            let lane = entry.info.acp.is_some();
            if lane {
                if term.try_wait().is_err() {
                    continue;
                }
                crate::input::working(&term, Turn::New);
                self.log.hear(entry, &term);
            }
            self.log.set(entry, |held| held.notes.clear());
            let text = if lane {
                shed_proto::frame(&shed_proto::Input::Prompt(notes.join("\n")))
            } else {
                notes.into_iter().map(|n| n + "\r").collect()
            };
            shed_core::host::spawn(move || term.write(text.as_bytes()).ok());
        }
    }

    pub(crate) fn children(&self, name: &str) -> impl Iterator<Item = &TerminalInfo> {
        let infos = self.entries.values().map(|e| &e.info);
        infos.filter(move |t| t.parent.as_ref().is_some_and(|p| p.name == name))
    }

    pub(crate) fn busy_children(&self, name: &str) -> bool {
        let running = |t: &&TerminalInfo| t.live();
        (self.children(name).filter(running)).any(|t| t.reported.is_none() || working(t))
    }

    pub(crate) fn orphans(&self, name: &str) -> Vec<String> {
        let ended = (self.children(name)).filter(|t| t.parent.as_ref().is_some_and(|p| !p.outlive));
        let running = ended.filter(|t| t.live());
        running.map(|t| t.name.clone()).collect()
    }
}
