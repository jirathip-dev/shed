use crate::call::{Call, Reply, json};
use crate::lock;

pub(super) fn call(cx: &mut Call<'_>) -> Reply {
    json(&lock(cx.registry).slots.view())
}
