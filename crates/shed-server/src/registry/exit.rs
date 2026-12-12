use super::{Registry, family::note, io::to_reported, life::report_fact, not_found};
use crate::flows::Driven;
use crate::lane::sessions;
use shed_core::Terminal;
use shed_core::runner::ExitStatus;
use shed_proto::flow::terminal::{Fact, Terminal as Table};
use shed_proto::{EventKind, Reported, RpcError, TerminalInfo};
use std::fs;
use std::os::unix::process::ExitStatusExt as _;
use std::sync::Arc;

pub(super) fn exit_code(status: ExitStatus) -> Option<i32> {
    status.code().or_else(|| status.signal().map(|s| 128 + s))
}

impl Registry {
    pub(crate) fn refresh(&mut self) -> Result<&mut Self, RpcError> {
        let (mut changed, mut notes, mut facts, mut exits) =
            (false, Vec::new(), Vec::new(), Vec::new());
        for (name, entry) in &mut self.entries {
            let Some(term) = &entry.term else { continue };
            let cur = term.changes();
            let idle_flip = term.idle_due() && entry.info.reported.is_none();
            if entry.seen_changes == Some(cur) && !idle_flip {
                continue;
            }
            entry.seen_changes = Some(cur);
            if entry.live() && term.try_wait().map_err(super::internal)?.is_some() {
                exits.push((name.clone(), Arc::clone(term)));
            }
            let reported = term.report().map(to_reported);
            let records: Vec<Reported> = term.records().into_iter().map(to_reported).collect();
            if let Some(r) = reported
                .as_ref()
                .filter(|r| entry.info.reported.as_ref() != Some(*r))
                && ["blocked", "waiting-approval", "rate-limited", "error"]
                    .contains(&r.state.as_str())
            {
                let what = [Some(&r.state), r.note.as_ref()].into_iter().flatten();
                notes.extend(note(
                    &entry.info,
                    &what.cloned().collect::<Vec<_>>().join(": "),
                ));
            }
            let news = records.iter().filter(|r| !entry.info.records.contains(r));
            let news = reported
                .iter()
                .filter(|r| entry.info.reported.as_ref() != Some(*r))
                .chain(news);
            for r in news {
                self.events
                    .emit(&entry.info, EventKind::State(Box::new(r.clone())));
            }
            let state = |r: &Option<Reported>| r.as_ref().map(|r| r.state.clone());
            let fact = report_fact(
                state(&entry.info.reported).as_deref(),
                state(&reported).as_deref(),
            );
            facts.extend(fact.filter(|_| entry.live()).map(|f| (name.clone(), f)));
            if (&entry.info.reported, &entry.info.records) != (&reported, &records) {
                (entry.info.reported, entry.info.records) = (reported, records);
                changed = true;
            }
        }
        for (name, fact) in facts {
            self.fact(&name, fact).ok();
        }
        for (name, term) in exits {
            if let Some(status) = term.try_wait().ok().flatten() {
                self.ended(&name, &term, status);
            }
        }
        self.deliver(notes);
        if changed {
            self.save();
        }
        Ok(self)
    }

    pub(crate) fn release_lanes(&self) -> Vec<Arc<Terminal>> {
        let (lanes, rest): (Vec<_>, Vec<_>) = (self.entries.values())
            .filter(|e| e.live())
            .filter_map(|e| Some((e.info.acp.is_some(), e.term.clone()?)))
            .partition(|(lane, _)| *lane);
        for (_, term) in &lanes {
            term.release();
        }
        rest.into_iter().map(|(_, term)| term).collect()
    }

    pub(crate) fn running(&self) -> Vec<(String, Arc<Terminal>)> {
        self.entries
            .values()
            .filter(|e| e.live())
            .filter_map(|e| Some((e.info.name.clone(), e.term.clone()?)))
            .collect()
    }

    pub(crate) fn to_wait(
        &self,
        name: &str,
    ) -> Result<(Option<Arc<Terminal>>, TerminalInfo), RpcError> {
        let entry = self.entry(name)?;
        Ok((entry.term.clone(), entry.info.clone()))
    }

    pub(crate) fn rm(
        &mut self,
        name: &str,
    ) -> Result<(TerminalInfo, impl FnOnce() + Send + use<>), RpcError> {
        self.fact(name, Fact::Rm)?;
        let (info, _, clear) = self.clear(name).ok_or_else(|| not_found(name))?;
        Ok((self.saved(info), clear))
    }

    pub(super) fn clear(
        &mut self,
        name: &str,
    ) -> Option<(
        TerminalInfo,
        Driven<Table>,
        impl FnOnce() + Send + 'static + use<>,
    )> {
        let mut entry = self.entries.remove(name)?;
        let files = self.files(name);
        let session = (entry.info.session.as_ref()).filter(|_| entry.info.acp.is_some());
        let (state, session) = (self.path.clone(), session.map(|s| s.id.clone()));
        let (named, leader) = (name.to_owned(), entry.leader);
        entry.info.flow = entry.flow.kept();
        self.save();
        Some((entry.info, entry.flow, move || {
            crate::flows::terminal::clear(leader);
            crate::sandbox::remove(&state, &named);
            crate::uploads::remove(&state, &named);
            for file in files.into_iter().flatten() {
                fs::remove_file(file).ok();
            }
            if let Some(id) = session {
                sessions::remove(&state, &id);
            }
        }))
    }
}

#[cfg(kani)]
mod laws {
    use super::exit_code;
    use shed_core::runner::ExitStatus;
    use std::os::unix::process::ExitStatusExt as _;

    #[kani::proof]
    #[kani::unwind(2)]
    fn every_exit_has_one_byte_code() {
        let status = ExitStatus::from_raw(kani::any());
        let code = exit_code(status);
        assert!(code.is_none_or(|c| (0..=255).contains(&c)));
        if status.success() {
            assert_eq!(code, Some(0));
        }
        if let Some(c) = status.code() {
            assert_eq!(code, Some(c));
        }
        if let Some(s) = status.signal() {
            assert!(s > 0 && code == Some(128 + s));
        }
        if code.is_none() {
            assert!(status.code().is_none() && status.signal().is_none());
        }
    }
}
