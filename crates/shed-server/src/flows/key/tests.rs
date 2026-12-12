use std::collections::BTreeMap;

use serde_json::json;
use shed_core::clock::unix_now;

use super::*;

fn terminal(name: &str, id: &str, life: &str) -> TerminalInfo {
    let t = json!({"name": name, "id": id, "labels": {}, "cwd": "/", "cmd": ["agent"],
        "keep": false, "state": "running", "exit": null, "pid": 7,
        "flow": {"state": life, "since": 0, "row": "T4"}});
    serde_json::from_value(t).unwrap()
}

fn flowed(name: &str, id: &str, to: &str) -> Event {
    Event {
        seq: 1,
        name: name.to_owned(),
        labels: BTreeMap::new(),
        parent: None,
        kind: EventKind::Flow {
            flow: FlowName::Terminal,
            id: id.to_owned(),
            from: "running".to_owned(),
            to: to.to_owned(),
            fact: "empty".to_owned(),
            row: "T26".to_owned(),
        },
        replay: false,
    }
}

fn shown(state: &Path, id: &str) -> ProxyKey {
    let keys = Keys::beside(state).ls();
    keys.into_iter().find(|k| k.id == id).unwrap()
}

fn at(state: &Path, id: &str) -> (State, String, KeyState) {
    let k = shown(state, id);
    let flow = k.flow.unwrap();
    (flow.state, flow.row, k.state)
}

fn owes(id: &str) -> bool {
    let mut owed = lock(&KEYS.owed);
    let found = owed.contains(&id.to_owned());
    owed.retain(|o| o != id);
    found
}

#[test]
fn a_key_ends_only_when_the_shed_there_says_its_run_id_is_gone() {
    let state = crate::temp_dir("flows-key-ends").join("state.json");
    let who = ("agent", "work");
    let (secret, key) = issue(&state, ("box", "lane", "r1"), who, false).unwrap();
    assert_eq!(
        at(&state, &key.id),
        (State::Issued, String::new(), KeyState::Live)
    );
    listed(&state, "box", &[terminal("lane", "r1", "gone")]);
    moved(&state, &flowed("box/lane", "r1", "gone"));
    assert_eq!(
        at(&state, &key.id).0,
        State::Issued,
        "only the run's answer speaks while it flies"
    );
    answered(&state, &key, &Ok(json!({"name": "box/lane", "id": "r1"})));
    assert_eq!(
        at(&state, &key.id),
        (State::InUse, "K1".into(), KeyState::Live)
    );
    assert_eq!(shown(&state, &key.id).terminal, "box/lane");
    listed(&state, "box", &[terminal("lane", "r0", "gone")]);
    listed(&state, "box", &[]);
    moved(&state, &flowed("box/lane", "r0", "gone"));
    moved(&state, &flowed("elsewhere/lane", "r1", "gone"));
    assert_eq!(
        at(&state, &key.id).0,
        State::InUse,
        "another run of the name, a listing without it and another machine end nothing"
    );
    listed(&state, "box", &[terminal("lane", "r1", "running")]);
    moved(&state, &flowed("box/lane", "r1", "exited"));
    assert_eq!(
        at(&state, &key.id).0,
        State::InUse,
        "exited is still ending its tree"
    );
    assert!(Keys::beside(&state).live(&secret).is_some());
    moved(&state, &flowed("box/lane", "r1", "gone"));
    assert_eq!(
        at(&state, &key.id),
        (State::Ended, "K6".into(), KeyState::Ended)
    );
    assert_eq!(Keys::beside(&state).live(&secret), None);

    let (_, refused) = issue(&state, ("box", "lane", "r2"), who, false).unwrap();
    let taken = RpcError::new(ErrorCode::NameTaken, "lane is running");
    answered(&state, &refused, &Err(taken));
    assert_eq!(
        at(&state, &refused.id),
        (State::Ended, "K2".into(), KeyState::Ended)
    );

    let (_, revoked) = issue(&state, ("box", "other", "r3"), who, false).unwrap();
    answered(&state, &revoked, &Ok(json!({"name": "box/other"})));
    revoke(&state, &revoked.id).unwrap();
    assert_eq!(
        at(&state, &revoked.id),
        (State::Ended, "K4".into(), KeyState::Revoked)
    );
    revoke(&state, &revoked.id).unwrap();
    let unknown = revoke(&state, "nope").unwrap_err();
    assert_eq!(unknown.code, ErrorCode::InvalidParams.code());

    let report = report();
    for row in ["K1", "K2", "K4", "K6", "K7"] {
        assert!(report.fired.contains_key(row), "{row}: {report:?}");
    }
    for fact in ["started", "refused", "alive", "gone", "revoke"] {
        assert!(
            !report.never_seen.iter().any(|f| f == fact),
            "{fact}: {report:?}"
        );
    }
}

#[test]
fn a_run_whose_answer_was_lost_is_looked_for_never_revoked_and_is_stuck_after_three_finds() {
    let state = crate::temp_dir("flows-key-lost").join("state.json");
    let (secret, key) = issue(&state, ("box", "lane", "r9"), ("agent", "work"), true).unwrap();
    let t0 = unix_now();
    let lost = RpcError::new(ErrorCode::NoLink, "box: no answer in 10 s");
    answered(&state, &key, &Err(lost));
    assert_eq!(
        at(&state, &key.id),
        (State::Issued, String::new(), KeyState::Live)
    );
    assert!(owes(&key.id), "find at once");
    assert!(
        Keys::beside(&state).live(&secret).is_some(),
        "never revoked"
    );
    for now in [t0 + 61, t0 + 122] {
        tick(&state, now);
        assert!(owes(&key.id), "find again at {}", now - t0);
    }
    tick(&state, t0 + 183);
    assert!(!owes(&key.id));
    let stuck = shown(&state, &key.id).flow.unwrap().stuck.unwrap();
    assert_eq!(
        (stuck.why.as_str(), stuck.row.as_str()),
        ("key-unknown", "K3")
    );
    assert_eq!(
        at(&state, &key.id).0,
        State::Issued,
        "K5: the caller's to route"
    );
    listed(&state, "box", &[terminal("lane", "r9", "running")]);
    assert_eq!(
        at(&state, &key.id),
        (State::InUse, "K1".into(), KeyState::Live)
    );
    let report = report();
    assert_eq!(report.stuck.get("key-unknown"), Some(&1));
    assert!(
        !report.never_seen.iter().any(|f| f == "unknown"),
        "{report:?}"
    );
}
