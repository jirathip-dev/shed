use std::collections::BTreeMap;

use serde_json::json;
use shed_core::clock::unix_now;
use shed_core::host::{Host, within};

use super::*;

fn terminal(name: &str, id: &str, life: &str) -> TerminalInfo {
    let t = json!({"name": name, "id": id, "labels": {}, "cwd": "/", "cmd": ["agent"],
        "keep": false, "exit": null, "pid": 7,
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

fn at(state: &Path, id: &str) -> (State, String) {
    let k = shown(state, id);
    let flow = k.flow.unwrap();
    (flow.state, flow.row)
}

fn owes(id: &str) -> bool {
    let held = held();
    let mut owed = lock(&held.owed);
    let found = owed.iter().any(|(o, _)| o == id);
    owed.retain(|(o, _)| o != id);
    found
}

fn alone(test: &str, f: impl FnOnce(&Path)) {
    let state = crate::temp_dir(test).join("state.json");
    let host = Host::new([].into(), ("".into(), "/".into()), None);
    within(Some(host), || f(&state));
}

#[test]
fn a_key_ends_only_when_the_shed_there_says_its_run_id_is_gone() {
    alone("flows-key-ends", |state| {
        let who = ("agent", "work");
        let (secret, key) = issue(state, ("box", "lane", "r1"), who, false).unwrap();
        assert_eq!(at(state, &key.id), (State::Issued, String::new()));
        listed(state, "box", &[terminal("lane", "r1", "gone")]);
        moved(state, &flowed("box/lane", "r1", "gone"));
        assert_eq!(
            at(state, &key.id).0,
            State::Issued,
            "only the run's answer speaks while it flies"
        );
        answered(state, &key, &Ok(json!({"name": "box/lane", "id": "r1"})));
        assert_eq!(at(state, &key.id), (State::InUse, "K1".into()));
        assert_eq!(shown(state, &key.id).terminal, "box/lane");
        listed(state, "box", &[terminal("lane", "r0", "gone")]);
        listed(state, "box", &[]);
        moved(state, &flowed("box/lane", "r0", "gone"));
        moved(state, &flowed("elsewhere/lane", "r1", "gone"));
        assert_eq!(
            at(state, &key.id).0,
            State::InUse,
            "another run of the name, a listing without it and another machine end nothing"
        );
        listed(state, "box", &[terminal("lane", "r1", "running")]);
        moved(state, &flowed("box/lane", "r1", "exited"));
        assert_eq!(
            at(state, &key.id).0,
            State::InUse,
            "exited is still ending its tree"
        );
        assert!(Keys::beside(state).live(&secret).is_some());
        moved(state, &flowed("box/lane", "r1", "gone"));
        assert_eq!(at(state, &key.id), (State::Ended, "K6".into()));
        assert_eq!(Keys::beside(state).live(&secret), None);

        let (_, refused) = issue(state, ("box", "lane", "r2"), who, false).unwrap();
        let taken = RpcError::new(ErrorCode::NameTaken, "lane is running");
        answered(state, &refused, &Err(taken));
        assert_eq!(at(state, &refused.id), (State::Ended, "K2".into()));

        let (_, revoked) = issue(state, ("box", "other", "r3"), who, false).unwrap();
        answered(state, &revoked, &Ok(json!({"name": "box/other"})));
        revoke(state, &revoked.id).unwrap();
        assert_eq!(at(state, &revoked.id), (State::Ended, "K4".into()));
        revoke(state, &revoked.id).unwrap();
        let unknown = revoke(state, "nope").unwrap_err();
        assert_eq!(unknown.code, ErrorCode::InvalidParams.code());

        let report = held().report();
        for row in ["K1", "K2", "K4", "K6", "K7"] {
            assert!(report.fired.contains_key(row), "{row}: {report:?}");
        }
        for fact in ["started", "refused", "alive", "gone", "revoke"] {
            assert!(
                !report.never_seen.iter().any(|f| f == fact),
                "{fact}: {report:?}"
            );
        }
    });
}

#[test]
fn a_run_whose_answer_was_lost_is_looked_for_never_revoked_and_is_stuck_after_three_finds() {
    alone("flows-key-lost", |state| {
        let (secret, key) = issue(state, ("box", "lane", "r9"), ("agent", "work"), true).unwrap();
        let t0 = unix_now();
        let lost = RpcError::new(ErrorCode::NoLink, "box: no answer in 10 s");
        answered(state, &key, &Err(lost));
        assert_eq!(at(state, &key.id), (State::Issued, String::new()));
        assert!(owes(&key.id), "find at once");
        assert!(Keys::beside(state).live(&secret).is_some(), "never revoked");
        for now in [t0 + 61, t0 + 122] {
            tick(state, now);
            assert!(owes(&key.id), "find again at {}", now - t0);
        }
        tick(state, t0 + 183);
        assert!(!owes(&key.id));
        let stuck = shown(state, &key.id).flow.unwrap().stuck.unwrap();
        assert_eq!(
            (stuck.why.as_str(), stuck.row.as_str()),
            ("key-unknown", "K3")
        );
        assert_eq!(
            at(state, &key.id).0,
            State::Issued,
            "K5: the caller's to route"
        );
        listed(state, "box", &[terminal("lane", "r9", "running")]);
        assert_eq!(at(state, &key.id), (State::InUse, "K1".into()));
        let report = held().report();
        assert_eq!(report.stuck.get("key-unknown"), Some(&1));
        assert!(
            !report.never_seen.iter().any(|f| f == "unknown"),
            "{report:?}"
        );
    });
}

#[test]
fn a_run_that_started_but_was_not_saved_keeps_its_key() {
    let state = crate::temp_dir("flows-key-unsaved").join("state.json");
    let (secret, key) = issue(&state, ("box", "", "r5"), ("agent", "work"), true).unwrap();
    let unsaved = RpcError::new(ErrorCode::NotSaved, "it is done but not saved");
    answered(&state, &key, &Err(unsaved));
    assert_eq!(at(&state, &key.id), (State::Issued, String::new()));
    assert!(owes(&key.id), "its run is looked for at once");
    assert!(Keys::beside(&state).live(&secret).is_some(), "it signs");
    listed(&state, "box", &[terminal("t1", "r5", "running")]);
    assert_eq!(at(&state, &key.id), (State::InUse, "K1".into()));
    assert_eq!(
        shown(&state, &key.id).terminal,
        "box/t1",
        "the listing names a run that was given no name"
    );
    assert!(Keys::beside(&state).live(&secret).is_some());
}

fn retried(state: &Path, run: &str) -> Vec<(String, ProxyKey)> {
    let issued = |_| issue(state, ("box", "lane", run), ("agent", "work"), true).unwrap();
    let all: Vec<_> = (0..3).map(issued).collect();
    for (_, key) in &all[..2] {
        let unsaved = RpcError::new(ErrorCode::NotSaved, "it is done but not saved");
        answered(state, key, &Err(unsaved));
    }
    all
}

#[test]
fn every_key_of_a_retried_run_moves_and_ends_with_it() {
    let state = crate::temp_dir("flows-key-retried").join("state.json");
    let (_, other) = issue(&state, ("box", "other", "r7"), ("agent", "work"), true).unwrap();
    answered(&state, &other, &Ok(json!({"name": "box/other"})));
    let all = retried(&state, "r6");
    answered(&state, &all[2].1, &Ok(json!({"name": "box/lane"})));
    moved(&state, &flowed("box/lane", "r6", "running"));
    for (secret, key) in &all {
        assert_eq!(at(&state, &key.id), (State::InUse, "K1".into()));
        assert!(Keys::beside(&state).live(secret).is_some());
    }
    moved(&state, &flowed("box/lane", "r6", "gone"));
    for (secret, key) in &all {
        assert_eq!(at(&state, &key.id), (State::Ended, "K6".into()));
        assert_eq!(Keys::beside(&state).live(secret), None);
    }
    assert_eq!(at(&state, &other.id).0, State::InUse, "another run's key");
}

#[test]
fn a_terminal_that_shares_another_s_run_id_moves_and_ends_only_its_own_key() {
    let state = crate::temp_dir("flows-key-shared").join("state.json");
    let who = ("agent", "work");
    let [first, second] = ["first", "second"].map(|name| {
        let (_, key) = issue(&state, ("box", name, "r13"), who, true).unwrap();
        answered(
            &state,
            &key,
            &Ok(json!({"name": format!("box/{name}"), "id": "r13"})),
        );
        key.id
    });
    let (_, lost) = issue(&state, ("box", "third", "r13"), who, true).unwrap();
    let cut = RpcError::new(ErrorCode::NoLink, "box: no answer in 10 s");
    answered(&state, &lost, &Err(cut));
    moved(&state, &flowed("box/second", "r13", "running"));
    assert_eq!(at(&state, &lost.id).0, State::Issued, "not its run");
    moved(&state, &flowed("box/second", "r13", "gone"));
    assert_eq!(at(&state, &second), (State::Ended, "K6".into()));
    assert_eq!(at(&state, &first).0, State::InUse, "first still runs");
    let there = |third: &str| {
        [
            terminal("first", "r13", "running"),
            terminal("second", "r13", "gone"),
            terminal("third", "r13", third),
        ]
    };
    listed(&state, "box", &there("running"));
    assert_eq!(at(&state, &first).0, State::InUse);
    assert_eq!(at(&state, &lost.id), (State::InUse, "K1".into()));
    listed(&state, "box", &there("gone"));
    assert_eq!(at(&state, &lost.id), (State::Ended, "K6".into()));
    assert_eq!(at(&state, &first).0, State::InUse, "first still runs");
    for (id, name) in [(&first, "first"), (&second, "second"), (&lost.id, "third")] {
        assert_eq!(shown(&state, id).terminal, format!("box/{name}"));
    }
}

#[test]
fn a_flow_event_names_the_terminal_of_a_run_that_was_given_no_name() {
    let state = crate::temp_dir("flows-key-unnamed").join("state.json");
    let (_, key) = issue(&state, ("box", "", "r14"), ("agent", "work"), true).unwrap();
    let cut = RpcError::new(ErrorCode::NoLink, "box: no answer in 10 s");
    answered(&state, &key, &Err(cut));
    moved(&state, &flowed("box/t1", "r14", "running"));
    assert_eq!(shown(&state, &key.id).terminal, "box/t1");
    moved(&state, &flowed("box/t2", "r14", "gone"));
    assert_eq!(at(&state, &key.id), (State::InUse, "K1".into()));
}

#[test]
fn a_retried_run_s_limit_is_its_signing_key_s_and_never_an_older_run_s() {
    let state = crate::temp_dir("flows-key-serving").join("state.json");
    let who =
        |account: &str| serving(&state, "box/lane").map(|(k, id)| (k.id, id, account == k.account));
    assert_eq!(who("work"), None, "no key");
    let all = retried(&state, "r11");
    answered(&state, &all[2].1, &Ok(json!({"name": "box/lane"})));
    let id = |n: usize| all[n].1.id.clone();
    assert_eq!(who("work"), Some((id(2), None, true)), "none has signed");
    let signers = Signers::beside(&state);
    signers.signed("another", Some("other"));
    for n in [0, 1, 2] {
        signers.signed(&id(n), Some("a1"));
        assert_eq!(who("work"), Some((id(n), Some("a1".into()), true)));
        signers.signed(&id(n), None);
    }
    signers.signed(&id(0), Some("a1"));
    let (_, spare) = issue(&state, ("box", "lane", "r11"), ("agent", "spare"), true).unwrap();
    answered(&state, &spare, &Ok(json!({"name": "box/lane"})));
    let signing = Some((id(0), Some("a1".into()), true));
    assert_eq!(who("work"), signing, "not the repeat's other account");
    let (_, next) = issue(&state, ("box", "lane", "r12"), ("agent", "spare"), true).unwrap();
    answered(&state, &next, &Ok(json!({"name": "box/lane"})));
    assert_eq!(
        who("spare"),
        Some((next.id, None, true)),
        "the run there now"
    );
}

#[test]
fn a_repeat_answered_with_its_ended_run_ends_its_key() {
    let state = crate::temp_dir("flows-key-repeat").join("state.json");
    let (secret, key) = issue(&state, ("box", "lane", "r8"), ("agent", "work"), true).unwrap();
    let gone = serde_json::to_value(terminal("box/lane", "r8", "gone")).unwrap();
    answered(&state, &key, &Ok(gone));
    assert_eq!(at(&state, &key.id), (State::Ended, "K2".into()));
    assert_eq!(Keys::beside(&state).live(&secret), None);
}

#[test]
fn a_run_that_ends_before_its_answer_arrives_is_looked_for() {
    let state = crate::temp_dir("flows-key-late").join("state.json");
    let all = retried(&state, "r10");
    let (secret, late) = &all[2];
    moved(&state, &flowed("box/lane", "r10", "gone"));
    assert_eq!(at(&state, &late.id).0, State::Issued, "its answer is due");
    let running = serde_json::to_value(terminal("box/lane", "r10", "running")).unwrap();
    answered(&state, late, &Ok(running));
    assert_eq!(at(&state, &late.id), (State::InUse, "K1".into()));
    assert!(owes(&late.id), "the answer may be older than the end");
    listed(&state, "box", &[terminal("lane", "r10", "gone")]);
    for (_, key) in &all {
        assert_eq!(at(&state, &key.id).0, State::Ended);
    }
    assert_eq!(Keys::beside(&state).live(secret), None);
}
