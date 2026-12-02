use crate::call::{Call, Reply, blocking, io_error, json};
use crate::lane::sessions;
use crate::lock;
use crate::proto::SessionsLsParams;

pub(super) async fn call(cx: &mut Call<'_>) -> Reply {
    let p: SessionsLsParams = cx.params()?;
    let state = lock(cx.registry).path.clone();
    let found = blocking(move || sessions::find(&state, &p)).await?;
    json(&found.map_err(io_error)?)
}
