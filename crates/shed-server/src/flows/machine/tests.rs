use std::path::Path;

use serde_json::json;

use super::*;
use crate::registry::Registry;

fn shared(state: &Path) -> Shared {
    let registry = Registry::load(state, Path::new("shed.sock"), Vec::new()).unwrap();
    Arc::new(Mutex::new(registry))
}

fn kept(state: State, since: u64, row: &str, by: Option<&str>) -> serde_json::Value {
    json!({"target": "user@box.example", "flow": {"state": state, "since": since, "row": row},
        "by": by})
}

fn at(links: &Links, name: &str) -> (State, String, Option<String>) {
    let all = lock(&links.machines.all);
    let e = &all[name];
    let flow = e.flow.kept();
    (flow.state, flow.row, e.by.clone())
}

#[test]
fn at_start_a_machine_gone_from_the_file_is_removed_by_file_and_one_removed_a_day_ago_is_dropped() {
    let dir = crate::temp_dir("machine-start");
    let state = dir.join("state.json");
    let now = unix_now();
    let saved = json!({
        "box": kept(State::Up, now - 50, "M4", Some("drover")),
        "old": kept(State::Removed, now - KEPT - 1, "M9", Some("drover")),
        "gone": kept(State::Removed, now - 100, "M9", Some("file")),
    });
    fs::write(kept_file(&state), saved.to_string()).unwrap();
    let links = Links::new(dir.join("config.toml"), dir.clone()).0;
    start(&links, &shared(&state), &state);
    let listed = ls(&links);
    let names: Vec<_> = listed.iter().map(|m| m.name.as_str()).collect();
    assert_eq!(names, ["box", "gone"]);
    assert_eq!(
        at(&links, "box"),
        (State::Removed, "M9".into(), Some("file".into()))
    );
    assert!(listed.iter().all(|m| m.link.is_none()));
    let written: serde_json::Value =
        serde_json::from_slice(&fs::read(kept_file(&state)).unwrap()).unwrap();
    assert_eq!(written["box"]["by"], "file", "{written}");
    assert!(written.get("old").is_none(), "{written}");
    assert_eq!(links.machines.flow().fired.get("M9"), Some(&1));
}

#[test]
fn a_changed_host_key_holds_the_machine_and_a_drain_moves_it_to_draining_and_back() {
    let dir = crate::temp_dir("machine-facts");
    let state = dir.join("state.json");
    let registry = shared(&state);
    let links = Links::new(dir.join("config.toml"), dir.clone()).0;
    let up = Flow {
        state: State::Up,
        since: 0,
        row: "M4".to_owned(),
        stuck: None,
    };
    let mut e = Entry {
        machine: machines::check("box", "user@box.example", None).unwrap(),
        flow: Driven::resume(&links.machines.report, &up),
        by: None,
        fed: None,
    };
    step(&links, &registry, "box", &mut e, Fact::Draining, 10);
    assert_eq!(
        (e.flow.kept().state, e.flow.kept().row),
        (State::Draining, "M13".into())
    );
    assert_eq!(
        e.flow.tick(10 + 3_600),
        None,
        "the caller owes the drain's end"
    );
    assert_eq!(
        e.flow.kept().stuck.map(|s| s.why),
        Some("drain-slow".into())
    );
    step(&links, &registry, "box", &mut e, Fact::Serving, 4_000);
    assert_eq!(
        (e.flow.kept().state, e.flow.kept().row),
        (State::Up, "M16".into())
    );
    step(&links, &registry, "box", &mut e, Fact::KeyMismatch, 4_010);
    assert_eq!(e.flow.kept().state, State::KeyChanged);
    step(&links, &registry, "box", &mut e, Fact::LinkUp, 4_020);
    assert_eq!(
        (e.flow.kept().state, e.flow.kept().row),
        (State::KeyChanged, "M10".into()),
        "a key_changed machine waits for the caller"
    );
    let report = links.machines.flow();
    let seen = ["draining", "serving", "key_mismatch"];
    assert!(
        seen.iter()
            .all(|f| !report.never_seen.contains(&(*f).to_owned()))
    );
}
