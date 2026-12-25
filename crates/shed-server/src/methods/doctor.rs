use crate::call::{Call, Reply, blocking, io_error, json};
use crate::lock;
use crate::proto::{DoctorParams, ErrorCode, RpcError};

pub(super) async fn call(cx: &mut Call<'_>) -> Reply {
    let DoctorParams { machine: _ } = cx.params()?;
    let hooks = lock(cx.registry).hooks.clone();
    let (hooks, paths) =
        hooks.ok_or_else(|| RpcError::new(ErrorCode::Internal, "no doctor in this server"))?;
    json(&blocking(move || (hooks.doctor)(&paths)).await?.map_err(io_error)?)
}
