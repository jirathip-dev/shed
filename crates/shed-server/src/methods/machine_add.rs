use crate::call::{Call, Reply, empty};
use crate::flows::machine;
use crate::machines::{check, refusal};
use crate::proto::MachineParams;

pub(super) fn call(cx: &mut Call<'_>) -> Reply {
    let p: MachineParams = cx.params()?;
    let m = check(&p.name, &p.target, p.ssh_config).map_err(refusal)?;
    m.picks().map_err(refusal)?;
    let by = &cx.session.source;
    machine::add(&cx.session.links, cx.registry, &m, by).map_err(refusal)?;
    Ok(empty())
}
