use crate::call::{Call, Reply};
use crate::proto::ModelsParams;

pub(super) async fn call(cx: &mut Call<'_>) -> Reply {
    let p: ModelsParams = cx.params()?;
    let now = shed_core::clock::unix_ms();
    cx.on_paths(move |paths| Ok(crate::models::ls(&paths.state, &p, now))).await
}
