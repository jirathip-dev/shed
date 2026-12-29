use crate::call::{Call, Reply, blocking, json};
use crate::proto::Target;

pub(super) async fn call(cx: &mut Call<'_>) -> Reply {
    let Target { name } = cx.params()?;
    let (mut info, remove) = {
        let mut reg = cx.reg()?;
        reg.settled(&name)?;
        reg.rm(&name)?
    };
    blocking(remove).await?;
    let closed = crate::cloud::end(cx.registry, &info).await;
    info.reported = crate::cloud::last(info.reported.take(), closed);
    let (hooks, state) = {
        let reg = cx.reg()?;
        (reg.hooks(), reg.path.clone())
    };
    info.cloud = crate::cloud::ended(&info, &state).or(info.cloud);
    let closing = info.clone();
    blocking(move || hooks.map(|h| (h.close)(&closing)))
        .await?;
    json(&info)
}
