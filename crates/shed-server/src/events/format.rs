use std::io::Write as _;
use std::sync::Arc;

use serde_json::Value;
use shed_proto::{EmitParams, Event, EventKind, Method};

use crate::call::Session;
use crate::{Shared, handover, lock};

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct FastTextEmit {
    name: String,
    event: String,
    text: String,
    #[serde(default)]
    parent_call: Option<String>,
    #[serde(default)]
    replay: bool,
}

pub(crate) async fn try_fast_text(registry: &Shared, session: &mut Session, line: &str) -> bool {
    if session.inside || session.protocol.is_none() || !session.readonly.is_empty() {
        return false;
    }
    let Some(params_json) = line
        .strip_prefix(r#"{"jsonrpc":"2.0","method":"emit","params":"#)
        .and_then(|rest| rest.strip_suffix('}'))
    else {
        return false;
    };
    let Ok(parsed) = serde_json::from_str::<FastTextEmit>(params_json) else {
        return false;
    };
    if parsed.event != "text" || parsed.name.contains(':') {
        return false;
    }
    let params = EmitParams {
        name: parsed.name,
        kind: EventKind::Text {
            text: parsed.text,
            parent_call: parsed.parent_call,
        },
        replay: parsed.replay,
    };
    session.busy = handover::enter(Method::Emit.name()).await;
    let work = {
        let mut reg = lock(registry);
        reg.emit_only(params)
            .ok()
            .flatten()
            .map(|after| (after, reg.providers.clone(), reg.path.clone()))
    };
    if let Some((after, providers, path)) = work {
        after.run(&providers, &path);
    }
    session.busy = None;
    tokio::task::coop::consume_budget().await;
    true
}

pub(super) fn line(buf: &mut Vec<u8>, kind_buf: &mut Vec<u8>, event: &Event) -> Arc<[u8]> {
    buf.clear();
    let head = write!(buf, "{{\"seq\":{},\"name\":", event.seq).is_ok()
        && serde_json::to_writer(&mut *buf, &event.name).is_ok()
        && buf.write_all(b",\"labels\":").is_ok()
        && serde_json::to_writer(&mut *buf, &event.labels).is_ok()
        && event.parent.as_ref().is_none_or(|p| {
            buf.write_all(b",\"parent\":").is_ok() && serde_json::to_writer(&mut *buf, p).is_ok()
        });
    if head
        && let EventKind::Text { text, parent_call } = &event.kind
        && buf.write_all(b",\"event\":\"text\",\"text\":").is_ok()
        && serde_json::to_writer(&mut *buf, text).is_ok()
        && parent_call.as_ref().is_none_or(|p| {
            buf.write_all(b",\"parent_call\":").is_ok()
                && serde_json::to_writer(&mut *buf, p).is_ok()
        })
    {
        if event.replay {
            buf.extend_from_slice(b",\"replay\":true");
        }
        buf.extend_from_slice(b"}\n");
        return Arc::from(buf.as_slice());
    }
    kind_buf.clear();
    if head
        && serde_json::to_writer(&mut *kind_buf, &event.kind).is_ok()
        && let Some(inner) = kind_buf
            .strip_prefix(b"{")
            .and_then(|r| r.strip_suffix(b"}"))
    {
        if !inner.is_empty() {
            buf.push(b',');
            buf.extend_from_slice(inner);
        }
        if event.replay {
            buf.extend_from_slice(b",\"replay\":true");
        }
        buf.extend_from_slice(b"}\n");
        return Arc::from(buf.as_slice());
    }
    buf.clear();
    serde_json::to_writer(&mut *buf, event).ok();
    buf.push(b'\n');
    Arc::from(buf.as_slice())
}

fn mask(v: &mut Value) {
    match v {
        Value::String(s) => *s = shed_core::redact(s, None),
        Value::Array(a) => a.iter_mut().for_each(mask),
        Value::Object(o) => o.values_mut().for_each(mask),
        _ => {}
    }
}

pub(crate) fn redacted<T: serde::Serialize + serde::de::DeserializeOwned>(t: &T) -> Option<T> {
    let mut v = serde_json::to_value(t).ok()?;
    mask(&mut v);
    serde_json::from_value(v).ok()
}
