use std::collections::BTreeMap;
use std::path::PathBuf;

use serde_json::{Value, to_value};
use shed_proto::flow::{Flow, Life};
use shed_proto::{Parent, Reported, Resources, RunParams, Target, TerminalInfo};

pub(crate) fn info(state: Life) -> TerminalInfo {
    let row = match state {
        Life::Running => "T4",
        _ => "T26",
    };
    let running = matches!(
        state,
        Life::Starting | Life::Running | Life::Asleep | Life::Done
    );
    TerminalInfo {
        name: "build".into(),
        id: "lane-7".into(),
        labels: BTreeMap::from([("issue".into(), "7".into()), ("role".into(), "impl".into())]),
        cwd: PathBuf::from("/home/user/project"),
        cmd: vec!["make".into(), "test".into()],
        keep: true,
        flow: Flow {
            state,
            since: 1_765_432_100,
            row: row.into(),
            stuck: None,
        },
        exit: (!running).then_some(0),
        pid: running.then_some(4242),
        reported: None,
        records: Vec::new(),
        idle_after: None,
        resources: running.then_some(RESOURCES),
        acp: None,
        session: None,
        parent: Some(lead()),
        mem_max_mb: None,
        redacted: false,
        account: None,
        auto: false,
        sandboxed: false,
        source: Some("orch".into()),
        cloud: None,
    }
}

fn lead() -> Parent {
    Parent {
        name: "lead".into(),
        outlive: false,
        notify: true,
    }
}

pub(crate) const RESOURCES: Resources = Resources {
    rss_mb: 52,
    cpu_pct: 3,
    agent_mb: None,
    work_mb: None,
};

pub(crate) fn done() -> Reported {
    Reported {
        state: "done".into(),
        note: Some("tests pass".into()),
        ..Reported::default()
    }
}

pub(crate) fn target() -> Value {
    to_value(Target {
        name: "build".into(),
    })
    .unwrap()
}

pub(crate) fn run_params() -> Value {
    to_value(RunParams {
        name: Some("build".into()),
        id: Some("lane-7".into()),
        replace: true,
        labels: info(Life::Running).labels,
        cwd: PathBuf::from("/home/user/project"),
        keep: true,
        idle_after: None,
        cmd: vec!["make".into(), "test".into()],
        model: None,
        effort: None,
        env: BTreeMap::new(),
        acp: None,
        policy: None,
        judge: Vec::new(),
        judge_secs: None,
        questions: false,
        resume: None,
        fork: None,
        portable_from: None,
        mcp_servers: Vec::new(),
        tools: None,
        no_default_mcp: false,
        trust_project: false,
        meta: None,
        no_hibernate: false,
        warm: false,
        machine: None,
        mem_max_mb: Some(4096),
        parent: Some(lead()),
        rows: None,
        cols: None,
        account: None,
        sandbox: None,
        cloud: None,
    })
    .unwrap()
}

pub(crate) fn running() -> Value {
    to_value(info(Life::Running)).unwrap()
}

pub(crate) fn exited() -> Value {
    to_value(info(Life::Gone)).unwrap()
}
