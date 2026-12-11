use super::{Entry, Registry};
use shed_core::proctree::{self, ProcessInfo};
use shed_proto::{Proc, RpcError, State};
use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet};

fn row(p: &ProcessInfo, depth: u32) -> Proc {
    let cpu = p.cpu.as_millis() * 100 / p.elapsed.as_millis().max(1000);
    Proc {
        pid: p.pid,
        ppid: p.ppid,
        depth,
        cpu_pct: u64::try_from(cpu).unwrap_or(u64::MAX),
        cpu_ms: u64::try_from(p.cpu.as_millis()).unwrap_or(u64::MAX),
        rss_mb: p.rss_bytes >> 20,
        elapsed_s: p.elapsed.as_secs(),
        ..Proc::default()
    }
}

pub(crate) fn with_commands(mut rows: Vec<Proc>) -> Vec<Proc> {
    let pids: Vec<i32> = rows.iter().map(|r| r.pid).collect();
    let mut commands = proctree::commands(&pids);
    for row in &mut rows {
        row.command = commands.remove(&row.pid).unwrap_or_default();
    }
    rows
}

impl Entry {
    pub(super) fn own(&self, pid: i32) -> bool {
        let acp = self.info.acp.is_some();
        Some(pid) == self.info.pid || (acp && self.agent.as_ref().is_none_or(|a| a.contains(&pid)))
    }

    fn tree(&self, procs: &[ProcessInfo]) -> Vec<ProcessInfo> {
        match (self.info.state, self.info.pid) {
            (State::Running, Some(pid)) => proctree::tree(procs, pid, &BTreeSet::new()),
            _ => Vec::new(),
        }
    }
}

impl Registry {
    pub(crate) fn leaders(&self) -> BTreeMap<String, i32> {
        let leader = |(n, e): (&String, &Entry)| Some((n.clone(), e.term.as_ref()?.pid()));
        self.entries.iter().filter_map(leader).collect()
    }

    pub(crate) fn procs(&self, name: &str, procs: &[ProcessInfo]) -> Result<Vec<Proc>, RpcError> {
        let entry = self.entry(name)?;
        let tree = entry.tree(procs);
        let mut by_parent: std::collections::HashMap<i32, Vec<&ProcessInfo>> =
            std::collections::HashMap::with_capacity(tree.len());
        let mut pids = std::collections::HashSet::with_capacity(tree.len());
        for p in &tree {
            pids.insert(p.pid);
            by_parent.entry(p.ppid).or_default().push(p);
        }
        let mut stack: Vec<(u32, &ProcessInfo)> = tree
            .iter()
            .filter(|p| !pids.contains(&p.ppid))
            .rev()
            .map(|p| (0, p))
            .collect();
        let mut rows = Vec::with_capacity(tree.len());
        while let Some((depth, p)) = stack.pop() {
            rows.push(Proc {
                own: entry.own(p.pid),
                ..row(p, depth)
            });
            if let Some(children) = by_parent.get(&p.pid) {
                stack.extend(children.iter().rev().map(|&c| (depth + 1, c)));
            }
        }
        Ok(rows)
    }

    pub(crate) fn top(&self, procs: &[ProcessInfo], n: usize) -> [Vec<Proc>; 2] {
        let mut by_parent: std::collections::HashMap<i32, Vec<i32>> =
            std::collections::HashMap::with_capacity(procs.len());
        for p in procs {
            by_parent.entry(p.ppid).or_default().push(p.pid);
        }
        let mut held = std::collections::HashMap::new();
        let mut queue = std::collections::VecDeque::new();
        for (name, entry) in &self.entries {
            if let (State::Running, Some(root)) = (entry.info.state, entry.info.pid) {
                queue.push_back(root);
                while let Some(pid) = queue.pop_front() {
                    if held.contains_key(&pid) {
                        continue;
                    }
                    held.insert(pid, name.as_str());
                    if let Some(children) = by_parent.get(&pid) {
                        queue.extend(children.iter().copied());
                    }
                }
            }
        }
        let live = procs.iter().filter(|p| !p.zombie);
        let mut rows: Vec<Proc> = live
            .map(|p| Proc {
                terminal: held.get(&p.pid).map(|&s| s.to_owned()),
                ..row(p, 0)
            })
            .collect();
        rows.sort_by_key(|r| Reverse(r.cpu_pct));
        let cpu = rows.iter().take(n).cloned().collect();
        rows.sort_by_key(|r| Reverse(r.rss_mb));
        rows.truncate(n);
        [cpu, rows]
    }
}
