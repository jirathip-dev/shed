use std::collections::BTreeSet;
use std::sync::Arc;
use std::time::Duration;

use shed_core::proctree::{self, ProcessInfo, ProcessTable as _};
use shed_proto::flow::terminal::Action;

use crate::call::blocking;
use crate::registry::GRACE;
use crate::{Shared, lock};

pub(crate) fn observe<'a>(
    exited: &'a [(String, String, Option<i32>)],
    procs: &[ProcessInfo],
) -> Vec<(&'a str, &'a str)> {
    let left = |leader: i32| !proctree::tree(procs, leader, &BTreeSet::new()).is_empty();
    let empty = exited.iter().filter(|(_, _, l)| !l.is_some_and(left));
    empty.map(|(n, id, _)| (n.as_str(), id.as_str())).collect()
}

pub(crate) fn left(leader: Option<i32>) -> bool {
    let Some(leader) = leader else {
        return false;
    };
    if proctree::gone(leader) {
        return false;
    }
    let procs = proctree::system().under(leader);
    procs.map_or(true, |p| {
        !proctree::tree(&p, leader, &BTreeSet::new()).is_empty()
    })
}

pub(crate) fn clear(leader: Option<i32>) {
    if let Some(pid) = leader {
        proctree::kill_tree(&proctree::system(), pid, Duration::ZERO, || {});
    }
}

async fn act(registry: Shared, leader: Option<i32>, orphans: Vec<String>, action: Action) {
    match action {
        Action::EndTree => {
            if let Some(pid) = leader {
                let end = move || proctree::kill_tree(&proctree::system(), pid, GRACE, || {});
                blocking(end).await.ok();
            }
            for child in orphans {
                crate::serve::kill(&registry, &child).await.ok();
            }
        }
        Action::Clear => {
            blocking(move || clear(leader)).await.ok();
        }
        Action::Start | Action::Wake | Action::Pass | Action::Restart => {}
    }
}

pub(crate) async fn drive(registry: &Shared, now: u64, look: bool) {
    let (cleared, acts, exited) = {
        let mut reg = lock(registry);
        let cleared = reg.tick(now);
        reg.stamp_late();
        (cleared, reg.acts(), look.then(|| reg.exited()))
    };
    for clear in cleared {
        blocking(clear).await.ok();
    }
    for (leader, orphans, action) in acts {
        tokio::spawn(act(Arc::clone(registry), leader, orphans, action));
    }
    let Some(exited) = exited.filter(|e| !e.is_empty()) else {
        return;
    };
    let unsure = |leader: i32| !proctree::gone(leader);
    let look = exited.iter().any(|(_, _, l)| l.is_some_and(unsure));
    let procs = blocking(move || look.then(|| proctree::system().list()).transpose());
    let Ok(Ok(procs)) = procs.await else {
        return;
    };
    let procs = procs.unwrap_or_default();
    let mut reg = lock(registry);
    for (name, id) in observe(&exited, &procs) {
        reg.empty(name, id);
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;
    use std::sync::Mutex;

    use shed_proto::flow::Life;

    use super::*;
    use crate::registry::Registry;

    fn group_alive(pgid: i32) -> bool {
        let procs = proctree::system().list().unwrap();
        procs.iter().any(|p| p.pgid == pgid && !p.zombie)
    }

    #[tokio::test]
    async fn a_program_that_leaves_a_child_has_it_ended_and_then_is_gone() {
        let state = crate::temp_dir("flows-end-tree").join("state.json");
        let mut reg = Registry::load(&state, Path::new("shed.sock"), Vec::new()).unwrap();
        let cmd = ["sh", "-c", "trap '' HUP; sleep 60 & exit 3"];
        let run = serde_json::json!({"name": "left", "cwd": "/", "cmd": cmd});
        reg.run(serde_json::from_value(run).unwrap(), "test")
            .unwrap();
        let term = Arc::clone(reg.live("left").unwrap());
        let leader = term.pid();
        let registry: Shared = Arc::new(Mutex::new(reg));
        let deadline = shed_core::clock::now() + shed_core::clock::PATIENCE;
        term.wait_until(|_| false, Some(deadline)).await.unwrap();
        lock(&registry).refresh().unwrap();
        assert!(group_alive(leader), "the child outlives its program");
        let now = shed_core::clock::unix_now();
        drive(&registry, now, true).await;
        let gone =
            move || shed_core::clock::poll(shed_core::clock::PATIENCE, || !group_alive(leader));
        assert!(blocking(gone).await.unwrap(), "the child is ended");
        drive(&registry, now + 2, true).await;
        assert_eq!(lock(&registry).get("left").unwrap().flow.state, Life::Gone);
        assert!(!group_alive(leader));
        let info = lock(&registry).get("left").unwrap();
        assert_eq!((info.exit, info.flow.row.as_str()), (Some(3), "T26"));
        assert!(info.flow.stuck.is_none());
    }
}
