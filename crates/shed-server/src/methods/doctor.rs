use crate::call::{Call, Reply, internal, io_error};
use crate::lock;
use crate::proto::DoctorParams;

pub(super) async fn call(cx: &mut Call<'_>) -> Reply {
    let DoctorParams { machine: _ } = cx.params()?;
    let hooks = lock(cx.registry).hooks;
    let hooks = hooks.ok_or_else(|| internal("no doctor in this server"))?;
    cx.on_paths(move |paths| (hooks.doctor)(paths).map_err(io_error)).await
}
