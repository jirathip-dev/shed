use crate::call::{Call, Reply, io_error};
use crate::providers;

pub(super) async fn call(cx: &mut Call<'_>) -> Reply {
    cx.on_paths(|paths| providers::known(&paths.state, &paths.providers()).map_err(io_error)).await
}
