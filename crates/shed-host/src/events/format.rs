use std::io::Write as _;
use std::sync::Arc;

use serde_json::Value;
use shed_proto::{Event, EventKind};

pub fn line(buf: &mut Vec<u8>, kind_buf: &mut Vec<u8>, event: &Event) -> Arc<[u8]> {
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

pub fn redacted<T: serde::Serialize + serde::de::DeserializeOwned>(t: &T) -> Option<T> {
    let mut v = serde_json::to_value(t).ok()?;
    mask(&mut v);
    serde_json::from_value(v).ok()
}
