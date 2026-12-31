use crate::registry::log::Held;
use crate::registry::{Change, Entry, Registry};
use shed_core::Terminal;
use shed_proto::flow::terminal::Fact;
use shed_proto::flow::{Flow, Life};
use shed_proto::{EventKind, RunParams, TerminalInfo};
use std::sync::Arc;

pub(super) fn running(
    p: RunParams,
    (name, id): (String, String),
    flow: Flow<Life>,
    mem_max_mb: Option<u64>,
    (redacted, auto, sandboxed): (bool, bool, bool),
    source: &str,
) -> TerminalInfo {
    TerminalInfo {
        name,
        id,
        labels: p.labels,
        cwd: p.cwd,
        cmd: p.cmd,
        keep: p.keep,
        flow,
        exit: None,
        pid: None,
        reported: None,
        records: Vec::new(),
        idle_after: p.idle_after,
        resources: None,
        acp: p.acp,
        session: None,
        parent: p.parent,
        mem_max_mb,
        redacted,
        auto,
        account: p.account,
        sandboxed,
        source: Some(source.to_owned()),
        cloud: None,
    }
}

impl Registry {
    pub(super) fn started(&mut self, held: Held, term: Terminal) {
        let mut entry = Entry::new(held, Some(Arc::new(term)), &self.life);
        entry.started = Some(shed_core::clock::now());
        let (name, acp) = (entry.info.name.clone(), entry.info.acp.is_some());
        let account_id = entry.account_id.clone();
        let account = entry.info.account.clone().map(|account| {
            let (was, why) = (None, "start".to_owned());
            EventKind::Account {
                account,
                account_id,
                was,
                why,
            }
        });
        for kind in [Some(EventKind::Started), account].into_iter().flatten() {
            self.log.append(&mut entry, Change::Emit(kind, false));
        }
        let fresh = entry.life() == Life::Free;
        self.entries.insert(name.clone(), entry);
        if fresh {
            self.fact(&name, Fact::Run).ok();
        }
        if !acp {
            self.fact(&name, Fact::Ready).ok();
        }
    }
}
