use super::Lane;
use shed_core::proctree::{self, ProcessInfo, ProcessTable as _};
use shed_proto::ChildProc;
use std::collections::BTreeSet;

fn top(children: &[ChildProc]) -> impl Iterator<Item = &ChildProc> {
    let below = |c: &ChildProc| children.iter().any(|p| p.pid == c.ppid);
    children.iter().filter(move |c| !below(c))
}

fn note(children: &[ChildProc]) -> Option<String> {
    let first = top(children).next()?;
    let cmd: String = first.command.chars().take(60).collect();
    let more = match top(children).skip(1).count() {
        0 => String::new(),
        n => format!(" +{n} more"),
    };
    Some(format!("running: {cmd} ({}m){more}", first.elapsed_s / 60))
}

fn same(a: &[ChildProc], b: &[ChildProc]) -> bool {
    let named = |c: &ChildProc| (c.pid, c.command.clone());
    top(a).map(named).eq(top(b).map(named))
}

impl Lane {
    pub(super) fn settle(&mut self) {
        if ["error", "rate-limited"].contains(&self.last.0.as_str()) || self.waits() {
            return;
        }
        let tool = (self.open.last()).and_then(|id| self.titles.get(id));
        let (state, note) = match (tool, &self.ended, note(&self.children)) {
            (Some((title, _)), ..) => ("running", Some(title.clone())),
            _ if self.turns > 0 => ("working", self.way.note()),
            (None, Some(_), Some(child)) => ("running", Some(child)),
            (None, Some(why), None) => ("done", Some(why.clone())),
            _ if ["blocked", "waiting-approval"].contains(&self.last.0.as_str()) => ("done", None),
            (None, None, _) => return,
        };
        let others = state == "running" && !same(&self.told, &self.children);
        if others || self.last != (state.to_owned(), note.clone()) {
            self.state(state, note);
        }
    }

    pub(super) fn tree(&mut self) -> Option<(i32, Vec<ProcessInfo>)> {
        let pid = self.pid?;
        let procs = proctree::system().under(pid).ok()?;
        let tree = proctree::tree(&procs, pid, &BTreeSet::new());
        self.seen = tree.iter().map(|p| p.pid).collect();
        Some((pid, tree))
    }

    pub(super) fn spawned(&mut self) -> Vec<ChildProc> {
        let Some((pid, mut new)) = self.tree() else {
            return Vec::new();
        };
        new.retain(|p| p.pid != pid && !self.own.contains(&p.pid));
        if new.is_empty() {
            return Vec::new();
        }
        let pids: Vec<i32> = (self.own.iter().copied())
            .chain(new.iter().map(|p| p.pid))
            .collect();
        let mut commands = proctree::commands(&pids);
        let program = |pid: &i32| commands.get(pid)?.split_whitespace().next();
        let agent: BTreeSet<&str> = self.own.iter().filter_map(program).collect();
        let mut jobs: BTreeSet<i32> = (new.iter().map(|p| p.pid))
            .filter(|p| program(p).is_some_and(|c| !agent.contains(c)))
            .collect();
        loop {
            let below = |p: &&ProcessInfo| jobs.contains(&p.ppid) && !jobs.contains(&p.pid);
            let more: Vec<i32> = new.iter().filter(below).map(|p| p.pid).collect();
            if more.is_empty() {
                break;
            }
            jobs.extend(more);
        }
        (new.into_iter().filter(|p| jobs.contains(&p.pid)))
            .filter_map(|p| {
                Some(ChildProc {
                    pid: p.pid,
                    ppid: p.ppid,
                    elapsed_s: p.elapsed.as_secs(),
                    command: commands.remove(&p.pid)?,
                })
            })
            .collect()
    }
}
