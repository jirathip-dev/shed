use crate::call::{Call, Reply};
use crate::proto::ReportParams;

pub(super) async fn call(cx: &mut Call<'_>) -> Reply {
    let p: ReportParams = cx.params()?;
    let now = shed_core::clock::unix_now();
    cx.on_paths(move |paths| Ok(crate::flows::report(&paths.state, p.since, now))).await
}
