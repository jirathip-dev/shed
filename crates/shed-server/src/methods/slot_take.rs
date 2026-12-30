use std::sync::Arc;

use crate::call::{Call, Reply, invalid, json};
use crate::lock;
use crate::proto::{Slot, Taken};

pub(super) async fn call(cx: &mut Call<'_>) -> Reply {
    let slot: Slot = cx.params()?;
    if slot.kind.is_empty() {
        return Err(invalid("a slot needs a kind"));
    }
    cx.session.slot = None;
    let held = Arc::clone(&lock(cx.registry).slots);
    let (lease, waited_s) = held.take(&slot).await;
    let admitted = lease.is_some();
    cx.session.slot = lease;
    json(&Taken { admitted, waited_s })
}
