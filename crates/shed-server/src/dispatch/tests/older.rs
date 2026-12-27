use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde_json::json;

use crate::call::{Session, empty};
use crate::dispatch::dispatch;
use crate::proto::{EventKind, EventsParams, Method, Request, TerminalInfo};
use crate::registry::{Registry, Stream};
use crate::{lock, temp_dir};
use serde_json::Value;
use shed_host::older::fill;

fn registry(name: &str) -> Registry {
    let dir = temp_dir(name);
    let reg = Registry::load(&dir.join("state.json"), &dir.join("shed.sock"), Vec::new());
    reg.expect("a registry")
}

fn filled(method: Method, protocol: u32, mut value: Value) -> Value {
    fill(method, Some(protocol), &mut value);
    value
}

#[test]
fn a_client_before_protocol_12_gets_each_state_it_decodes_and_a_newer_one_none() {
    let accounts = json!([{"flow": {"state": "signed_in"}}, {"flow": {"state": "at_limit"}}, {}]);
    let keys = json!([{"flow": {"state": "in_use"}}, {"flow": {"state": "ended"}}]);
    let old = filled(Method::AccountLs, 11, accounts.clone());
    assert_eq!(
        old,
        json!([{"flow": {"state": "signed_in"}, "state": "ready"},
        {"flow": {"state": "at_limit"}, "state": "limited"}, {"state": "signed-out"}])
    );
    let old = filled(Method::ProxyKeys, 11, keys.clone());
    assert_eq!(old[0]["state"], "live");
    assert_eq!(old[1]["state"], "ended");
    let gone = filled(Method::Kill, 11, json!({"flow": {"state": "gone"}}));
    assert_eq!(gone["state"], "exited");
    assert_eq!(filled(Method::AccountLs, 12, accounts.clone()), accounts);
    assert_eq!(filled(Method::ProxyKeys, 12, keys.clone()), keys);
}

#[derive(Debug, serde::Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
enum State025 {
    Running,
    Exited,
}

#[derive(Debug, serde::Deserialize)]
#[expect(dead_code, reason = "0.2.5's required fields, read only to decode")]
struct Terminal025 {
    name: String,
    labels: std::collections::BTreeMap<String, String>,
    cwd: std::path::PathBuf,
    cmd: Vec<String>,
    keep: bool,
    state: State025,
    exit: Option<i32>,
    pid: Option<i32>,
}

#[tokio::test]
async fn a_protocol_11_client_decodes_ls_in_its_own_terminal_shape() {
    let reg = Arc::new(Mutex::new(registry("protocol-11")));
    let mut session = Session {
        protocol: Some(11),
        ..Session::default()
    };
    let run = serde_json::json!({"name": "old", "cwd": "/", "cmd": ["sleep", "60"]});
    let ran = dispatch(&reg, &mut session, &Request::new(2, Method::Run, run)).await;
    let listed = dispatch(&reg, &mut session, &Request::new(3, Method::Ls, empty())).await;
    lock(&reg).live("old").map(|t| t.kill(Duration::ZERO)).ok();
    let ran: Terminal025 = serde_json::from_value(ran.expect("run")).expect("0.2.5 run");
    let listed: Vec<Terminal025> = serde_json::from_value(listed.expect("ls")).expect("0.2.5 ls");
    assert_eq!(ran.state, State025::Running);
    let states: Vec<_> = listed.iter().map(|t| (t.name.as_str(), &t.state)).collect();
    assert_eq!(states, [("old", &State025::Running)]);
}

#[derive(Debug, Default, serde::Deserialize)]
#[serde(default, deny_unknown_fields)]
struct Provider051 {
    agent: Value,
    auth_errors: Value,
    auth_failures: Value,
    balance: Value,
    cache: Value,
    caller: Value,
    caller_var: Value,
    calls: Value,
    capabilities: Value,
    command_output: Value,
    config_dir_var: Value,
    credentials: Value,
    default_folder: Value,
    driver: Value,
    effort_args: Value,
    efforts: Value,
    env: Value,
    execute: Value,
    icon: Value,
    id: Value,
    install: Value,
    limit: Value,
    login: Value,
    login_share: Value,
    logout: Value,
    model_args: Value,
    model_env: Value,
    model_used: Value,
    models: Value,
    name: Value,
    price: Value,
    proxy: Value,
    quota: Value,
    remote_login: Value,
    resets: Value,
    sandbox: Value,
    scrub: Value,
    session: Value,
    session_files: Value,
    settings_var: Value,
    setup_files: Value,
    setup_ignore: Value,
    stale_lock: Value,
    status: Value,
    status_read: Value,
    stream: Value,
    token: Value,
    token_var: Value,
    usage: Value,
}

#[tokio::test]
async fn a_protocol_13_client_decodes_every_agent_record_with_the_keys_it_knows() {
    let reg = Arc::new(Mutex::new(registry("protocol-13")));
    let mut coded = Vec::new();
    for protocol in [13, 14] {
        let mut session = Session {
            protocol: Some(protocol),
            ..Session::default()
        };
        let request = Request::new(2, Method::Agents, empty());
        let answer = dispatch(&reg, &mut session, &request).await;
        let mut agents = answer.expect("agents");
        let records: Vec<Value> = (agents.as_array_mut().into_iter().flatten())
            .filter_map(|a| a.get_mut("provider").map(Value::take))
            .collect();
        coded.push((records.iter()).any(|r| r.get("limit_errors").is_some()));
        assert!(!records.is_empty());
        if protocol == 13 {
            for record in records {
                serde_json::from_value::<Provider051>(record).expect("0.5.1 agents");
            }
        }
    }
    assert_eq!(coded, [false, true]);
}

#[test]
fn bug_767_fill_maps_every_legacy_method_and_flow_state_before_protocol_12() {
    let terminal_methods = [
        Method::AgentsInstall,
        Method::Attach,
        Method::Get,
        Method::Kill,
        Method::LabelSet,
        Method::Ls,
        Method::Rm,
        Method::Run,
        Method::State,
    ];
    let terminal_flows = [
        ("starting", "running"),
        ("running", "running"),
        ("asleep", "running"),
        ("done", "running"),
        ("exited", "exited"),
        ("gone", "exited"),
        ("", "exited"),
    ];
    for method in terminal_methods {
        for (flow, want) in terminal_flows {
            for protocol in [None, Some(1), Some(11)] {
                let mut one = json!({"flow": {"state": flow}});
                fill(method, protocol, &mut one);
                assert_eq!(one["state"], want, "{method:?} {protocol:?} {flow}");
            }
            for protocol in [Some(12), Some(13)] {
                let orig = json!({"flow": {"state": flow}});
                let mut val = orig.clone();
                fill(method, protocol, &mut val);
                assert_eq!(val, orig, "{method:?} {protocol:?} {flow}");
            }
        }
    }
    let account_methods = [
        Method::AccountAdd,
        Method::AccountLs,
        Method::AccountSet,
        Method::AccountStatus,
    ];
    let account_flows = [
        ("signed_in", "ready"),
        ("at_limit", "limited"),
        ("switched", "limited"),
        ("signed_out", "signed-out"),
        ("", "signed-out"),
    ];
    for method in account_methods {
        for (flow, want) in account_flows {
            let mut val = json!([{"flow": {"state": flow}}]);
            fill(method, Some(11), &mut val);
            assert_eq!(val[0]["state"], want, "{method:?} {flow}");
        }
    }
    for (flow, want) in [("issued", "live"), ("in_use", "live"), ("ended", "ended")] {
        let mut val = json!([{"flow": {"state": flow}}]);
        fill(Method::ProxyKeys, Some(11), &mut val);
        assert_eq!(val[0]["state"], want, "proxy key {flow}");
    }
    let mut preset = json!({"flow": {"state": "gone"}, "state": "custom"});
    fill(Method::Get, Some(11), &mut preset);
    assert_eq!(preset["state"], "custom");
    let mut unrelated = json!({"flow": {"state": "running"}});
    fill(Method::Hello, Some(11), &mut unrelated);
    assert!(unrelated.get("state").is_none());
}

#[test]
fn a_client_before_protocol_13_gets_a_window_of_zeros_where_none_was_reported() {
    let turn = json!({"input": 1, "cache_read": 2, "cache_write": 3, "output": 4});
    let bare = json!({"session": {"id": "s", "usage": {"turn": turn}}});
    let zeros = json!({"used": 0, "size": 0, "turn": turn});
    for (method, value, at) in [
        (Method::Get, bare.clone(), "/session/usage"),
        (Method::Ls, json!([bare]), "/0/session/usage"),
        (
            Method::Wait,
            json!({"terminal": bare}),
            "/terminal/session/usage",
        ),
        (
            Method::Read,
            json!({"events": [{"seq": 1, "event": "session", "id": "s", "usage": {"turn": turn}}]}),
            "/events/0/usage",
        ),
    ] {
        let old = filled(method, 12, value.clone());
        assert_eq!(old.pointer(at), Some(&zeros), "{method:?}");
        assert_eq!(filled(method, 13, value.clone()), value, "{method:?}");
    }
    let read = json!({"events": [{"seq": 1, "event": "usage", "turn": turn}, {"seq": 2, "event": "reply", "text": ""}]});
    let old = filled(Method::Read, 12, read.clone());
    let both = json!([{"seq": 1, "event": "usage", "used": 0, "size": 0, "turn": turn}, read["events"][1]]);
    assert_eq!(old["events"], both);
    assert_eq!(filled(Method::Read, 13, read.clone()), read);
    let known = json!({"session": {"id": "s", "usage": {"used": 5, "size": 9}}});
    assert_eq!(filled(Method::Get, 12, known.clone()), known);
    let none = json!({"session": {"id": "s"}});
    assert_eq!(filled(Method::Get, 12, none.clone()), none);
}

#[tokio::test]
async fn an_events_stream_before_protocol_13_carries_a_window_in_every_usage() {
    let mut reg = registry("protocol-12-events");
    let info = json!({"name": "t", "labels": {}, "cwd": "/", "cmd": [], "keep": false,
        "flow": {"state": "running", "since": 0, "row": "T4"}, "exit": null, "pid": null});
    let info: TerminalInfo = serde_json::from_value(info).expect("a terminal");
    let seen = [12, 13].map(|protocol| {
        let session = Session {
            protocol: Some(protocol),
            ..Session::default()
        };
        match reg.subscribe(EventsParams::default(), &session) {
            Stream::Events(sub) => sub,
            _ => unreachable!("events gives an events stream"),
        }
    });
    let bare = json!({"turn": {"input": 1, "cache_read": 0, "cache_write": 0, "output": 2}});
    let mut usage = bare.clone();
    usage["event"] = json!("usage");
    for kind in [
        usage,
        json!({"event": "session", "id": "s", "usage": bare}),
        json!({"event": "session", "id": "s"}),
    ] {
        let kind: EventKind = serde_json::from_value(kind).expect("an event kind");
        reg.log.events.emit(&info, kind);
    }
    let [old, new] = seen.map(|mut sub| {
        let lines = sub.take();
        let parse = |line: &[u8]| serde_json::from_slice::<Value>(line).expect("JSON");
        lines.iter().map(|line| parse(line)).collect::<Vec<_>>()
    });
    let window = |event: &Value| [event.get("used").cloned(), event.get("size").cloned()];
    assert_eq!(window(&old[0]), [Some(json!(0)), Some(json!(0))]);
    assert_eq!(window(&old[1]["usage"]), [Some(json!(0)), Some(json!(0))]);
    assert_eq!(window(&new[0]), [None, None]);
    assert_eq!(window(&new[1]["usage"]), [None, None]);
    assert_eq!(old[0]["turn"], bare["turn"]);
    assert_eq!(old[2], new[2]);
    assert_eq!(old[2].get("usage"), None);
}

#[derive(Debug, serde::Deserialize, PartialEq, Eq)]
struct Usage12 {
    used: u64,
    size: u64,
}

#[tokio::test]
async fn a_window_no_agent_reported_is_zeros_on_disk_and_to_protocol_12_and_absent_to_13() {
    let path = temp_dir("window-on-disk").join("state.json");
    let zeros = json!({"used": 0, "size": 0});
    let filling = json!({"used": 7, "size": 0});
    let saved = |name: &str, usage: &Value| {
        json!({"name": name, "labels": {}, "cwd": "/", "cmd": ["x"], "keep": false, "exit": 0,
            "flow": {"state": "exited", "since": 0, "row": "T4"}, "pid": null, "acp": "fake",
            "session": {"id": name, "usage": usage}})
    };
    let terminals = [
        saved("bare", &json!({})),
        saved("filling", &filling),
        saved("zeros", &zeros),
    ];
    let file = json!({"version": 2, "terminals": terminals});
    std::fs::write(&path, file.to_string()).expect("a state file");
    let log = path.with_file_name("sessions").join("zeros.jsonl");
    std::fs::create_dir_all(log.parent().expect("a folder")).expect("the sessions folder");
    let lines = [
        json!({"event": "usage"}),
        json!({"event": "usage", "used": 0, "size": 0}),
        json!({"event": "session", "id": "zeros", "usage": zeros}),
    ];
    std::fs::write(&log, lines.map(|l| l.to_string()).join("\n")).expect("a transcript");
    let reg = Registry::load(&path, &path.with_file_name("shed.sock"), Vec::new());
    let reg = Arc::new(Mutex::new(reg.expect("a registry")));

    let kept: Value =
        serde_json::from_slice(&std::fs::read(&path).expect("the file")).expect("JSON");
    let on_disk = |at: usize| kept["terminals"][at]["session"]["usage"].clone();
    assert_eq!(
        [on_disk(0), on_disk(1), on_disk(2)],
        [zeros.clone(), filling, zeros]
    );

    let ask = async |protocol, method, params| {
        let mut session = Session {
            protocol: Some(protocol),
            ..Session::default()
        };
        let asked = dispatch(&reg, &mut session, &Request::new(1, method, params)).await;
        asked.expect("an answer")
    };
    let read = json!({"name": "zeros", "events": true});
    let new = ask(13, Method::Ls, empty()).await;
    let usage = |at: usize| new[at]["session"]["usage"].clone();
    assert_eq!(
        [usage(0), usage(1), usage(2)],
        [json!({}), json!({"used": 7}), json!({})]
    );
    let new = ask(13, Method::Read, read.clone()).await;
    let bare = json!({"seq": 1, "event": "usage"});
    assert_eq!(new["events"][0], bare);
    assert_eq!(new["events"][1], json!({"seq": 2, "event": "usage"}));
    assert_eq!(new["events"][2]["usage"], json!({}));

    let old = ask(12, Method::Read, read).await;
    let events = &old["events"];
    for usage in [&events[0], &events[1], &events[2]["usage"]] {
        let usage = serde_json::from_value::<Usage12>(usage.clone()).expect("protocol 12's usage");
        assert_eq!(usage, Usage12 { used: 0, size: 0 });
    }
}
