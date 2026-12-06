use crate::call::{Call, Reply, blocking, json};
use crate::proto::UploadParams;

pub(super) async fn call(cx: &mut Call<'_>) -> Reply {
    let p: UploadParams = cx.params()?;
    let state = {
        let reg = cx.reg()?;
        reg.get(&p.name)?;
        reg.path.clone()
    };
    let cap = crate::config::upload_max();
    json(&blocking(move || crate::uploads::save(&state, p, cap)).await??)
}
