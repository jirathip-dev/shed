use serde_json::Value;

use crate::call::{Call, empty};
use crate::registry::Stream;

pub(super) fn call(cx: &mut Call<'_>) -> Value {
    cx.session.stream = Some(Stream::Changes(cx.session.links.changes.subscribe()));
    empty()
}
