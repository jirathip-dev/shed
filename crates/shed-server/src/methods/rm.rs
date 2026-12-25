use crate::call::{Call, Reply, blocking, json};
use crate::proto::Target;

pub(super) async fn call(cx: &mut Call<'_>) -> Reply {
    let Target { name } = cx.params()?;
    let (mut info, remove) = cx.reg()?.rm(&name)?;
    blocking(remove).await?;
    let note = crate::cloud::end(cx.registry, &info).await;
    if let Some(note) = note {
        info.reported = Some(crate::cloud::lost(note));
    }
    let hooks = cx.reg()?.hooks();
    let closing = info.clone();
    blocking(move || hooks.map(|h| (h.close)(&closing)))
        .await?;
    json(&info)
}
