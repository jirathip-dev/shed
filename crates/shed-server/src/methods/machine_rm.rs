use crate::call::{Call, Reply, empty};
use crate::flows::machine;
use crate::machines::refusal;
use crate::proto::Target;

pub(super) fn call(cx: &mut Call<'_>) -> Reply {
    let Target { name } = cx.params()?;
    let by = &cx.session.source;
    machine::rm(&cx.session.links, cx.registry, &name, by).map_err(refusal)?;
    Ok(empty())
}
