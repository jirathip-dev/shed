use crate::call::{Call, Reply, io_error};
use crate::lane::sessions;
use crate::proto::SessionsLsParams;

pub(super) async fn call(cx: &mut Call<'_>) -> Reply {
    let p: SessionsLsParams = cx.params()?;
    cx.on_paths(move |paths| sessions::find(&paths.state, &p).map_err(io_error)).await
}
