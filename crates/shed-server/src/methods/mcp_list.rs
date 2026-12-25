use crate::call::{Call, Reply, blocking, json};
use crate::lock;
use crate::tools::registry;

pub(super) async fn call(cx: &mut Call<'_>) -> Reply {
    let state = lock(cx.registry).path.clone();
    let listed = blocking(move || registry::list(&state)).await??;
    json(&listed)
}
