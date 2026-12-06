use crate::registry::{Entry, Registry};
use shed_core::Terminal;
use shed_proto::{EventKind, RunParams, State, TerminalInfo};
use std::sync::Arc;

pub(super) fn running(
    p: RunParams,
    name: String,
    pid: i32,
    mem_max_mb: Option<u64>,
    (redacted, auto, sandboxed): (bool, bool, bool),
    source: &str,
) -> TerminalInfo {
    TerminalInfo {
        name,
        labels: p.labels,
        cwd: p.cwd,
        cmd: p.cmd,
        keep: p.keep,
        state: State::Running,
        exit: None,
        pid: Some(pid),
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
    }
}

impl Registry {
    pub(super) fn started(&mut self, info: TerminalInfo, term: Terminal) {
        self.events.emit(&info, EventKind::Started);
        if let Some(account) = info.account.clone() {
            let (was, why) = (None, "start".to_owned());
            self.events
                .emit(&info, EventKind::Account { account, was, why });
        }
        let entry = Entry {
            started: Some(shed_core::clock::now()),
            ..Entry::new(info, Some(Arc::new(term)))
        };
        self.entries.insert(entry.info.name.clone(), entry);
    }
}
