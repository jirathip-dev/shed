use serde_json::Value;

use crate::proto::Method;

const FLOW_ONLY_PROTOCOL: u32 = 12;

pub(crate) fn fill(method: Method, protocol: Option<u32>, value: &mut Value) {
    if protocol >= Some(FLOW_ONLY_PROTOCOL) {
        return;
    }
    let state: fn(&str) -> &'static str = match method {
        Method::AgentsInstall
        | Method::Attach
        | Method::Get
        | Method::Kill
        | Method::LabelSet
        | Method::Ls
        | Method::Rm
        | Method::Run
        | Method::State => terminal,
        Method::AccountAdd | Method::AccountLs | Method::AccountSet | Method::AccountStatus => {
            account
        }
        Method::ProxyKeys => key,
        _ => return,
    };
    let one = std::slice::from_mut(value);
    let all = match one {
        [Value::Array(items)] => items.as_mut_slice(),
        _ => one,
    };
    for item in all {
        if let Value::Object(fields) = item {
            let flow = fields.get("flow").and_then(|f| f.get("state"));
            let was = state(flow.and_then(Value::as_str).unwrap_or_default());
            fields.entry("state").or_insert_with(|| was.into());
        }
    }
}

fn terminal(flow: &str) -> &'static str {
    match flow {
        "starting" | "running" | "asleep" | "done" => "running",
        _ => "exited",
    }
}

fn account(flow: &str) -> &'static str {
    match flow {
        "signed_in" => "ready",
        "at_limit" | "switched" => "limited",
        _ => "signed-out",
    }
}

fn key(flow: &str) -> &'static str {
    match flow {
        "ended" => "ended",
        _ => "live",
    }
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex};
    use std::time::Duration;

    use serde_json::json;

    use super::*;
    use crate::call::{Session, empty};
    use crate::dispatch::dispatch;
    use crate::proto::Request;
    use crate::registry::Registry;
    use crate::{lock, temp_dir};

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
        let accounts =
            json!([{"flow": {"state": "signed_in"}}, {"flow": {"state": "at_limit"}}, {}]);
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
        let listed: Vec<Terminal025> =
            serde_json::from_value(listed.expect("ls")).expect("0.2.5 ls");
        assert_eq!(ran.state, State025::Running);
        let states: Vec<_> = listed.iter().map(|t| (t.name.as_str(), &t.state)).collect();
        assert_eq!(states, [("old", &State025::Running)]);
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
}
