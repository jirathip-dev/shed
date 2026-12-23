use std::io::{BufRead as _, BufReader};
use std::os::unix::net::UnixStream;
use std::path::Path;
use std::time::Duration;

use serde_json::{Value, json};
use shed_client::Conn;
use shed_server::Paths;
use shed_server::clock;
use shed_server::proto::Method;

use super::{code, guard, hook, raw, shed_ok, start};
use crate::common::{Server, temp_dir};

fn median(mut ms: Vec<f64>) -> (f64, f64, f64) {
    ms.sort_by(f64::total_cmp);
    (ms[ms.len() / 2], ms[0], ms[ms.len() - 1])
}

fn row(what: &str, target: &str, (median, low, high): (f64, f64, f64)) {
    println!("{what:<58} {median:>9.3}   target {target:<22} range {low:.3} to {high:.3}");
}

fn timed(f: impl FnOnce()) -> f64 {
    let start = clock::now();
    f();
    start.elapsed().as_secs_f64() * 1000.0
}

const BLOCKED: &str = "const lanes = await shed.ls({ labels: { fleet: 'perf' } });
const blocked = lanes.filter((t) => t.reported?.state === 'blocked');
return Promise.all(blocked.map(async (t) => {
  const { text } = await shed.read({ name: t.name, lines: 15 });
  return { name: t.name, note: t.reported.note ?? null, tail: text.split('\\n') };
}));";

#[test]
#[ignore = "a report, not a check: just script-bench"]
fn speed_report() {
    let dir = temp_dir("script-speed");
    let _server = Server::start(&dir);
    let names: Vec<String> = (0..8).map(|i| format!("lane{i}")).collect();
    for name in &names {
        start(&dir, name);
        shed_ok(
            &dir,
            &["state", name, "blocked", "--note", "Bash: cargo test"],
        );
    }
    let reads: Vec<Vec<&str>> = names
        .iter()
        .map(|n| vec!["read", n, "--lines", "15"])
        .collect();
    let per_call = (0..RUNS).map(|_| {
        timed(|| {
            shed_ok(&dir, &["ls", "--label", "fleet=perf", "--json"]);
            for r in &reads {
                shed_ok(&dir, r);
            }
        })
    });
    let per_call = median(per_call.collect());
    row("ls and 8 reads as 9 shed commands, ms", "", per_call);
    let ls = median(
        (0..RUNS)
            .map(|_| timed(|| shed_ok(&dir, &["ls", "--label", "fleet=perf", "--json"])))
            .collect(),
    );
    row("one shed ls, ms", "", ls);
    let one = median(
        (0..RUNS)
            .map(|_| timed(|| _ = code(&dir, BLOCKED)))
            .collect(),
    );
    row(
        "one script request for the same (connect, hello, script), ms",
        "at most 1.5 x one ls",
        one,
    );
    guard_rows(&dir);
    read_rows(&dir);
}

const RUNS: usize = 5;

fn guard_rows(dir: &Path) {
    let gets = "for (let i = 0; i < 2000; i++) { await shed.get({ name: 'lane0' }); } return 0;";
    let states = "for (let i = 0; i < 2000; i++) { await shed.state({ name: 'lane0', state: 'blocked' }); } return 0;";
    guard(dir, "allow", "run");
    let unguarded = median((0..RUNS).map(|_| timed(|| _ = code(dir, gets))).collect());
    let guarded = median(
        (0..RUNS)
            .map(|_| timed(|| assert_eq!(code(dir, states)["result"], 0)))
            .collect(),
    );
    row(
        "target 2: 2,000 state calls through one guard, the run, ms",
        "under 2,000",
        guarded,
    );
    row(
        "target 2: 2,000 get calls, no guard, the run, ms",
        "",
        unguarded,
    );
    let added = (guarded.0 - unguarded.0) / 2000.0;
    println!(
        "{:<58} {added:>9.3}   target under 1 ms",
        "target 2: added a call, at most (state with guard - get), ms"
    );
    hook(
        dir,
        "exec python3 -c 'import json, sys; json.loads(sys.stdin.read())'",
    );
    let few = "for (let i = 0; i < 200; i++) { await shed.state({ name: 'lane0', state: 'blocked' }); } return 0;";
    let per_call_guard = median(
        (0..RUNS)
            .map(|_| timed(|| assert_eq!(code(dir, few)["result"], 0)) / 200.0)
            .collect(),
    );
    row(
        "target 2: a process a call (200 state calls), a call, ms",
        "",
        per_call_guard,
    );
    std::fs::remove_file(Paths::in_dir(dir).config).unwrap();
}

fn read_rows(dir: &Path) {
    let read_p99 = |busy: bool| {
        let spinning: Vec<UnixStream> = (0..if busy { 8 } else { 0 })
            .map(|_| raw(dir, &json!({ "code": "while (true) {}" })))
            .collect();
        let mut conn = Conn::connect(&Paths::in_dir(dir).socket).unwrap();
        clock::sleep(Duration::from_millis(200));
        let mut ms: Vec<f64> = (0..2000)
            .map(|_| {
                timed(|| {
                    _ = conn
                        .call::<_, Value>(Method::Read, &json!({ "name": "lane0" }))
                        .unwrap();
                })
            })
            .collect();
        for stream in spinning {
            let fuel = BufReader::new(stream).lines().nth(1).unwrap().unwrap();
            assert!(fuel.contains("\"FUEL\""), "{fuel}");
        }
        ms.sort_by(f64::total_cmp);
        ms[ms.len() * 99 / 100]
    };
    let idle = median((0..RUNS).map(|_| read_p99(false)).collect());
    let busy = median((0..RUNS).map(|_| read_p99(true)).collect());
    row("target 6: another client's read, p99, idle, ms", "", idle);
    row(
        "target 6: another client's read, p99, 8 scripts spinning, ms",
        "at most 3",
        busy,
    );
}
