use std::collections::BTreeMap;

use serde_json::{Value, json, to_value};
use shed_proto::flow::{Link, account::State as AccountFlow};
use shed_proto::{Change, Handover, MemLevel, Proc, Sample};

pub(crate) fn changes() -> Vec<Change> {
    let (provider, name, machine) = ("claude".to_owned(), "work".to_owned(), "box".to_owned());
    vec![
        Change::AccountAdded {
            provider: provider.clone(),
            name: name.clone(),
            state: AccountFlow::SignedOut,
        },
        Change::AccountState {
            provider: provider.clone(),
            name: name.clone(),
            state: AccountFlow::AtLimit,
        },
        Change::AccountRemoved { provider, name },
        Change::LinkAdded {
            machine: machine.clone(),
            state: Link::Down,
        },
        Change::LinkState {
            machine: machine.clone(),
            state: Link::Up,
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

pub(crate) fn proc(pid: i32, terminal: Option<&str>) -> Proc {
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

pub(crate) fn sample(at: u64) -> Sample {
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

pub(crate) const ORCH: &str = "/home/user/.cargo/bin/orch";

pub(crate) fn source() -> Value {
    json!({"tool": "orch", "releases": "https://example.com/orch/releases/download", "tag": "build-1a2b3c4"})
}

pub(crate) fn install(staged: Option<&str>) -> Value {
    json!({"live": "orch 0.4.0 (4254d78)", "staged": staged, "prev": null})
}

pub(crate) fn handover() -> Value {
    to_value(Handover {
        from: "4254d78".into(),
        to: "1a2b3c4".into(),
        terminals: 12,
    })
    .unwrap()
}
