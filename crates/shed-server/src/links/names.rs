use serde_json::Value;

use crate::proto::{Method, Request, Route};

pub(crate) fn remote(method: Method, request: &Request) -> Option<(String, Value)> {
    if method == Method::Run && request.params.get("fork").is_some_and(|v| !v.is_null()) {
        return None;
    }
    let field = match method.route()? {
        Route::Machine => "machine",
        Route::Name => "name",
    };
    let value = request.params.get(field)?.as_str()?;
    let (machine, name) = match field {
        "machine" => (value, None),
        _ => value.split_once('/').map(|(m, n)| (m, Some(n)))?,
    };
    let mut params = request.params.clone();
    match name {
        Some(name) => _ = params.as_object_mut()?.insert("name".into(), name.into()),
        None => _ = params.as_object_mut()?.remove(field),
    }
    Some((machine.to_owned(), params))
}

pub(super) fn named(method: Method, value: &mut Value, machine: &str) {
    match method {
        Method::AccountLogin => tag(value.get_mut("terminal"), machine),
        Method::AccountAdd | Method::AccountSet | Method::AccountStatus => {
            tag(value.get_mut("login"), machine);
        }
        Method::AccountLs => {
            let list = value.as_array_mut().into_iter().flatten();
            list.for_each(|a| tag(a.get_mut("login"), machine));
        }
        Method::AccountUse => {
            let moved = value.get_mut("moved").and_then(Value::as_array_mut);
            moved
                .into_iter()
                .flatten()
                .for_each(|t| tag(Some(t), machine));
            let stayed = value.get_mut("stayed").and_then(Value::as_array_mut);
            let stayed = stayed.into_iter().flatten();
            stayed.for_each(|s| tag(s.get_mut("terminal"), machine));
        }
        Method::AccountAnswer | Method::AccountRm | Method::Agents | Method::AgentsMatch => {}
        _ => prefix(value, machine),
    }
}

fn tag(value: Option<&mut Value>, machine: &str) {
    if let Some(name) = value.filter(|v| v.is_string()) {
        *name = format!("{machine}/{}", name.as_str().unwrap_or_default()).into();
    }
}

fn prefix(value: &mut Value, machine: &str) {
    match value {
        Value::Array(list) => list.iter_mut().for_each(|v| prefix(v, machine)),
        Value::Object(o) => {
            if let Some(Value::String(name)) = o.get_mut("name") {
                *name = format!("{machine}/{name}");
            }
            if let Some(terminal) = o.get_mut("terminal") {
                prefix(terminal, machine);
            }
            for key in ["top_cpu", "top_mem"] {
                let procs = o.get_mut(key).and_then(Value::as_array_mut);
                for p in procs.into_iter().flatten() {
                    tag(p.get_mut("terminal"), machine);
                }
            }
        }
        _ => {}
    }
}
