use std::sync::Arc;

use crate::call::{Call, Reply, empty, io_error};
use crate::lock;
use crate::proto::SlotLimits;

pub(super) fn call(cx: &mut Call<'_>) -> Reply {
    let limits: SlotLimits = cx.params()?;
    let held = Arc::clone(&lock(cx.registry).slots);
    held.limit(limits).map_err(io_error)?;
    Ok(empty())
}
