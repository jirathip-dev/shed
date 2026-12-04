use std::collections::BTreeMap;
use std::path::PathBuf;

use serde_json::{Value, json, to_value};
use shed_proto::flow::{Class, Differs, Flow, FlowName, FlowReport, Mode};
use shed_proto::{
    AccountState, Change, CheckStatus, DoctorCheck, DoctorParams, ExecParams, ExecResult,
    FileParams, Handover, HandoverCheckParams, HandoverParams, Hello, Link, LinkState,
    MachineParams, MachineStats, MemLevel, Method, Proc, Report, ReportParams, Sample, Sandbox,
    Span, State, StatsParams, TerminalInfo,
};

use crate::terminal::info;

pub(crate) fn changes() -> Vec<Change> {
    let (provider, name, machine) = ("claude".to_owned(), "work".to_owned(), "box".to_owned());
    vec![
        Change::AccountAdded {
            provider: provider.clone(),
            name: name.clone(),
            state: AccountState::SignedOut,
        },
        Change::AccountState {
            provider: provider.clone(),
            name: name.clone(),
            state: AccountState::Limited,
        },
        Change::AccountRemoved { provider, name },
        Change::LinkAdded {
            machine: machine.clone(),
            state: LinkState::Down,
        },
        Change::LinkState {
            machine: machine.clone(),
            state: LinkState::Up,
        },
        Change::LinkRemoved { machine },
        Change::SecretSet {
            name: "BOAT_API_KEY".into(),
        },
        Change::SecretRemoved {
            name: "BOAT_API_KEY".into(),
        },
    ]
}

fn links_example() -> (Value, Value) {
    let link = |state, error: Option<&str>| Link {
        state,
        since: 1_762_416_000,
        flow: Some(Flow {
            state: match state {
                LinkState::Up => shed_proto::flow::Link::Up,
                _ => shed_proto::flow::Link::Down,
            },
            since: 1_762_416_000,
            row: if error.is_some() { "L2" } else { "L1" }.to_owned(),
            stuck: None,
        }),
        error: error.map(str::to_owned),
        down_since: error.map(|_| 1_762_415_000),
        hello: None,
        os: None,
        arch: None,
        home: None,
        proxy: None,
    };
    let up = Link {
        hello: Some(Hello {
            build: "4254d78".into(),
            ..Hello::ours()
        }),
        os: Some("linux".into()),
        arch: Some("x86_64".into()),
        home: Some(PathBuf::from("/home/user")),
        proxy: Some(41_234),
        ..link(LinkState::Up, None)
    };
    let refused = "SHED_VERSION: shed 0.1.0 here, 0.2.0 on old; install the same version on both";
    let links = BTreeMap::from([("box", up), ("old", link(LinkState::Down, Some(refused)))]);
    (json!({}), to_value(links).unwrap())
}

fn stats_example() -> (Value, Value) {
    let since = Some(1_762_416_000);
    let stats = MachineStats {
        now: sample(1_762_416_090),
        history: vec![sample(1_762_416_060)],
        top_cpu: vec![proc(4242, Some("box/lane-1"))],
        top_mem: vec![proc(4242, Some("box/lane-1"))],
    };
    let params = StatsParams {
        since,
        top: Some(1),
        machine: None,
    };
    (to_value(params).unwrap(), to_value(stats).unwrap())
}

fn proc(pid: i32, terminal: Option<&str>) -> Proc {
    Proc {
        pid,
        ppid: 4200,
        depth: 1,
        cpu_pct: 85,
        cpu_ms: 510_000,
        rss_mb: 1_200,
        elapsed_s: 600,
        command: "cargo test --workspace".into(),
        terminal: terminal.map(str::to_owned),
        own: false,
    }
}

fn sample(at: u64) -> Sample {
    Sample {
        at,
        load_per_cpu: 0.25,
        mem_pressure_pct: 42,
        mem_level: Some(MemLevel::Normal),
        mem_free_mb: 9_500,
        mem_total_mb: 16_384,
        swap_used_mb: 512,
        swap_out_pages: 12_000,
        disk_free_mb: 120_000,
        disk_total_mb: 460_000,
        cpus: 8,
        uptime_s: 86_400,
        terminals: BTreeMap::from([("exited".into(), 1), ("working".into(), 2)]),
    }
}

fn report_example() -> (Value, Value) {
    let terminal = FlowReport {
        flow: FlowName::Terminal,
        mode: Mode::Shadow,
        subjects: 4,
        fired: BTreeMap::from([("T1".into(), 4), ("T4".into(), 4), ("T9".into(), 1)]),
        never_seen: vec!["replace".into(), "expired".into()],
        unexpected: BTreeMap::new(),
        stuck: BTreeMap::from([("tree-left".into(), 1)]),
        disagreements: vec![Class {
            kind: Differs::Action,
            row: "T9".into(),
            table: "end-tree".into(),
            code: "exited".into(),
            count: 1,
            first: 1_762_416_000,
            last: 1_762_416_000,
            sample: "build".into(),
        }],
    };
    let params = ReportParams {
        since: Some(1_762_000_000),
        machine: None,
    };
    let report = Report {
        build: "4254d78".into(),
        since: 1_762_000_000,
        flows: vec![terminal],
    };
    (to_value(params).unwrap(), to_value(report).unwrap())
}

fn doctor_example() -> (Value, Value) {
    let check = |check: &str, status, detail: &str| DoctorCheck {
        check: check.into(),
        status,
        detail: detail.into(),
    };
    let checks = vec![
        check("socket", CheckStatus::Ok, "/run/user/1000/shed/shed.sock"),
        check(
            "account",
            CheckStatus::Fail,
            "claude/work signed out; fix: shed account login claude work",
        ),
        check(
            "flows",
            CheckStatus::Warn,
            "2 shadow disagreements in 24 h; see shed flow report",
        ),
    ];
    let params = DoctorParams {
        machine: Some("box".into()),
    };
    (to_value(params).unwrap(), to_value(checks).unwrap())
}

pub(crate) fn example(method: Method) -> Option<(Value, Value)> {
    Some(match method {
        Method::FlowReport => report_example(),
        Method::MachineStats => stats_example(),
        Method::MachineLinks => links_example(),
        Method::Changes => (json!({}), json!({})),
        Method::Exec => (
            to_value(ExecParams {
                cmd: vec!["git".into(), "status".into(), "--short".into()],
                cwd: Some(PathBuf::from("/home/user/project")),
                timeout: Some(30.0),
                stdin: Vec::new(),
                env: BTreeMap::from([("GIT_PAGER".into(), "cat".into())]),
                machine: Some("box".into()),
                sandbox: Some(Sandbox {
                    write: vec![PathBuf::from("/home/user/project")],
                    hosts: vec!["github.com".into()],
                    ..Sandbox::default()
                }),
            })
            .unwrap(),
            to_value(ExecResult {
                code: 0,
                stdout: b" M src/lib.rs\n".to_vec(),
                stderr: Vec::new(),
            })
            .unwrap(),
        ),
        Method::FileRead => (
            to_value(FileParams {
                path: PathBuf::from("/home/user/project/CHANGELOG.md"),
                data: None,
                lines: Some(Span { start: 3, end: 3 }),
                mode: None,
                machine: None,
            })
            .unwrap(),
            json!(b"## 1.2.0\n"),
        ),
        Method::FileWrite => (
            to_value(FileParams {
                path: PathBuf::from("/home/user/project/VERSION"),
                data: Some(b"1.3.0\n".to_vec()),
                lines: None,
                mode: Some(0o600),
                machine: None,
            })
            .unwrap(),
            json!({}),
        ),
        Method::MachineAdd => (
            to_value(MachineParams {
                name: "box".into(),
                target: "user@box.example".into(),
            })
            .unwrap(),
            json!({}),
        ),
        Method::MachineRm => (json!({"name": "box"}), json!({})),
        Method::Doctor => doctor_example(),
        Method::TerminalProcs => {
            let agent = Proc {
                depth: 0,
                ppid: 1,
                pid: 4200,
                cpu_pct: 3,
                cpu_ms: 18_000,
                rss_mb: 180,
                command: "node agent.js".into(),
                own: true,
                ..proc(4200, None)
            };
            let procs = vec![agent, proc(4242, None)];
            (json!({"name": "lane-1"}), to_value(procs).unwrap())
        }
        Method::HandoverCheck => (
            to_value(HandoverCheckParams {
                build: "1a2b3c4".into(),
                candidate: PathBuf::from("/home/user/.cargo/bin/shed.new"),
            })
            .unwrap(),
            handover(),
        ),
        Method::Handover => (
            to_value(HandoverParams {
                build: "1a2b3c4".into(),
            })
            .unwrap(),
            handover(),
        ),
        Method::InstallFind => (
            source(),
            json!({"tag": "build-1a2b3c4", "assets": {"drover-aarch64-apple-darwin": "9f86d081884c7d65"}}),
        ),
        Method::InstallLs | Method::InstallBack => (json!({"dest": DROVER}), install(None)),
        Method::InstallStage => (
            json!({"source": source(), "build": "1a2b3c4", "dest": DROVER}),
            install(Some("drover 0.4.0 (1a2b3c4)")),
        ),
        Method::InstallSwap => (json!({"dest": DROVER, "build": "1a2b3c4"}), install(None)),
        Method::AgentsInstall => (json!({"id": "claude-acp"}), agents_install()),
        _ => return None,
    })
}

const DROVER: &str = "/home/user/.cargo/bin/drover";

fn source() -> Value {
    json!({"tool": "drover", "releases": "https://github.com/o/drover/releases/download", "tag": "build-1a2b3c4"})
}

fn install(staged: Option<&str>) -> Value {
    json!({"live": "drover 0.4.0 (4254d78)", "staged": staged, "prev": null})
}

fn agents_install() -> Value {
    let cmd = [
        "/usr/local/bin/shed",
        "agents",
        "add",
        "claude-acp",
        "--update",
    ];
    to_value(TerminalInfo {
        name: "agents-install-claude-acp".into(),
        labels: BTreeMap::new(),
        cmd: cmd.map(Into::into).into(),
        keep: false,
        parent: None,
        source: Some("shed-desktop".into()),
        ..info(State::Running)
    })
    .unwrap()
}

fn handover() -> Value {
    to_value(Handover {
        from: "4254d78".into(),
        to: "1a2b3c4".into(),
        terminals: 12,
    })
    .unwrap()
}
