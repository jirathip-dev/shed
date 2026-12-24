use serde_json::Value;

use crate::proto::Method;

const FLOW_ONLY_PROTOCOL: u32 = 12;

pub fn fill(method: Method, protocol: Option<u32>, value: &mut Value) {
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
