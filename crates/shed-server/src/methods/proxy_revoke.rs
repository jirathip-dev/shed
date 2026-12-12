use crate::call::{Call, Reply, empty};
use crate::proto::KeyId;

pub(super) fn call(cx: &mut Call<'_>) -> Reply {
    let KeyId { id } = cx.params()?;
    crate::flows::key::revoke(&cx.reg()?.path, &id)?;
    Ok(empty())
}
