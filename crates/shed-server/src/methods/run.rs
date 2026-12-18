use crate::call::{Call, Reply, json};
use crate::proto::{ErrorCode, RpcError, RunParams};

pub(super) fn call(cx: &mut Call<'_>) -> Reply {
    let mut reg = cx.reg()?;
    let p: RunParams = cx.params()?;
    if p.portable_from.is_some() && (cx.session.inside || cx.session.link) {
        return Err(RpcError::new(
            ErrorCode::InvalidParams,
            "portable_from requires a local client",
        ));
    }
    let spare = p.warm.then(|| p.clone());
    let source = &cx.session.source;
    let info = reg.run(p, source)?;
    let spare = spare.and_then(|p| reg.warm_up(p, source));
    for name in [Some(info.name.clone()), spare].into_iter().flatten() {
        if let Some(term) = reg.fresh(&name) {
            crate::serve::watch(cx.registry, term);
        }
    }
    json(&info)
}
