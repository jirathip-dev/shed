use serde_json::Value;

use crate::proto::{AcpUsage, Event, EventKind, Method};

const FLOW_ONLY_PROTOCOL: u32 = 12;
const OPTIONAL_WINDOW_PROTOCOL: u32 = 13;

pub fn fill(method: Method, protocol: Option<u32>, value: &mut Value) {
    if protocol >= Some(OPTIONAL_WINDOW_PROTOCOL) {
        return;
    }
    let state: Option<fn(&str) -> &'static str> = match method {
        _ if protocol >= Some(FLOW_ONLY_PROTOCOL) => None,
        Method::AgentsInstall
        | Method::Attach
        | Method::Get
        | Method::Kill
        | Method::LabelSet
        | Method::Ls
        | Method::Rm
        | Method::Run
        | Method::State => Some(terminal),
        Method::AccountAdd | Method::AccountLs | Method::AccountSet | Method::AccountStatus => {
            Some(account)
        }
        Method::ProxyKeys => Some(key),
        _ => None,
    };
    if method == Method::Read {
        let events = value.get_mut("events").and_then(Value::as_array_mut);
        for logged in events.into_iter().flatten() {
            match logged.get("event").and_then(Value::as_str) {
                Some("usage") => window(Some(logged)),
                Some("session") => window(logged.get_mut("usage")),
                _ => {}
            }
        }
        return;
    }
    let one = std::slice::from_mut(value);
    let all = match one {
        [Value::Array(items)] => items.as_mut_slice(),
        _ => one,
    };
    for item in all {
        for at in ["/session/usage", "/terminal/session/usage"] {
            window(item.pointer_mut(at));
        }
        if let (Some(state), Value::Object(fields)) = (state, item) {
            let flow = fields.get("flow").and_then(|f| f.get("state"));
            let was = state(flow.and_then(Value::as_str).unwrap_or_default());
            fields.entry("state").or_insert_with(|| was.into());
        }
    }
}

fn window(usage: Option<&mut Value>) {
    if let Some(usage) = usage.and_then(Value::as_object_mut) {
        for field in ["used", "size"] {
            usage.entry(field).or_insert_with(|| 0.into());
        }
    }
}

pub fn usage(kind: &mut EventKind) -> Option<&mut AcpUsage> {
    match kind {
        EventKind::Usage(usage) => Some(usage),
        EventKind::Session(session) => session.usage.as_mut(),
        _ => None,
    }
}

pub fn zero(usage: Option<&mut AcpUsage>) {
    if let Some(usage) = usage {
        usage.used.get_or_insert(0);
        usage.size.get_or_insert(0);
    }
}

pub fn unzero(usage: Option<&mut AcpUsage>) {
    if let Some(usage) = usage
        && usage.size.take_if(|size| *size == 0).is_some()
    {
        usage.used.take_if(|used| *used == 0);
    }
}

#[must_use]
pub fn event(protocol: Option<u32>, event: &Event) -> Option<Event> {
    let counted = matches!(event.kind, EventKind::Usage(_) | EventKind::Session(_));
    if protocol >= Some(OPTIONAL_WINDOW_PROTOCOL) || !counted {
        return None;
    }
    let mut event = event.clone();
    zero(Some(usage(&mut event.kind)?));
    Some(event)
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
