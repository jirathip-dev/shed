use crate::call::{Call, Reply, blocking, json};
use crate::lock;
use crate::proto::ModelsParams;

pub(super) async fn call(cx: &mut Call<'_>) -> Reply {
    let p: ModelsParams = cx.params()?;
    let state = lock(cx.registry).path.clone();
    let now = shed_core::clock::unix_ms();
    json(&blocking(move || crate::models::ls(&state, &p, now)).await?)
}
