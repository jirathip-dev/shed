use crate::call::{Call, Reply, json};

pub(super) fn call(cx: &mut Call<'_>) -> Reply {
    json(&crate::flows::machine::ls(&cx.session.links))
}
