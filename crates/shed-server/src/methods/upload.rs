use crate::call::{Call, Reply};
use crate::proto::UploadParams;

pub(super) async fn call(cx: &mut Call<'_>) -> Reply {
    let p: UploadParams = cx.params()?;
    cx.reg()?.get(&p.name)?;
    let cap = crate::config::upload_max();
    cx.on_paths(move |paths| crate::uploads::save(&paths.state, p, cap)).await
}
