use crate::call::{Call, Reply, json};
use crate::lock;

pub(super) fn call(cx: &mut Call<'_>) -> Reply {
    let p: crate::proto::StateParams = cx.params()?;
    let mut reg = lock(cx.registry);
    reg.refresh().ok();
    let was = reg.get(&p.name).ok().and_then(|t| t.reported);
    let info = reg.state(p)?;
    let id = reg.account_id(&info.name);
    crate::accounts::reported(cx.registry, &reg, (&info, id), was.as_ref());
    json(&info)
}
