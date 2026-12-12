use crate::flows::Driven;
use crate::registry::{Entry, Registry};
use shed_core::Terminal;
use shed_proto::flow::terminal::{Fact, Terminal as Table};
use shed_proto::{EventKind, RunParams, State, TerminalInfo};
use std::sync::Arc;

pub(super) fn running(
    p: RunParams,
    (name, id): (String, String),
    pid: i32,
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
        state: State::Running,
        flow: shed_proto::flow::Flow {
            state: shed_proto::flow::Life::Free,
            since: 0,
            row: String::new(),
            stuck: None,
        },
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
    pub(super) fn started(
        &mut self,
        info: TerminalInfo,
        term: Terminal,
        flow: Option<Driven<Table>>,
    ) {
        self.events.emit(&info, EventKind::Started);
        if let Some(account) = info.account.clone() {
            let (was, why) = (None, "start".to_owned());
            self.events
                .emit(&info, EventKind::Account { account, was, why });
        }
        let fresh = flow.is_none();
        let flow = flow.unwrap_or_else(|| self.driven(shed_core::clock::unix_now()));
        let (name, acp) = (info.name.clone(), info.acp.is_some());
        let entry = Entry {
            started: Some(shed_core::clock::now()),
            ..Entry::new(info, Some(Arc::new(term)), flow)
        };
        self.entries.insert(name.clone(), entry);
        if fresh {
            self.fact(&name, Fact::Run).ok();
        }
        if !acp {
            self.fact(&name, Fact::Ready).ok();
        }
    }
}
