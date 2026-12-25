use crate::call::{Call, Reply, json};

pub(super) fn call(cx: &mut Call<'_>) -> Reply {
    let p: crate::proto::StateParams = cx.params()?;
    let mut reg = cx.reg()?;
    let was = reg.get(&p.name).ok().and_then(|t| t.reported);
    let info = reg.state(p)?;
    crate::accounts::reported(cx.registry, &reg, &info, was.as_ref());
    json(&info)
}
