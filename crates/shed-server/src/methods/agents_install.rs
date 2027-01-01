use crate::agents;
use crate::call::{Call, Reply, internal, invalid, json};
use crate::proto::{AgentsInstall, ErrorCode, RpcError, RunParams};

pub(super) fn call(cx: &mut Call<'_>) -> Reply {
    if cx.session.link {
        let why = "agents.install runs installers on the host: local-socket clients only";
        return Err(RpcError::new(ErrorCode::LocalOnly, why));
    }
    let p: AgentsInstall = cx.params()?;
    if !agents::safe(&p.id) {
        return Err(invalid(format!("bad agent id {:?}", p.id)));
    }
    let name = format!("agents-install-{}", p.id);
    let mut reg = cx.reg()?;
    match reg.get(&name) {
        Ok(info) if info.live() => {
            reg.repeated(&name);
            return json(&info);
        }
        Ok(_) => reg.rm(&name)?.1(),
        Err(_) => {}
    }
    let exe = shed_core::host::exe().map_err(internal)?;
    let dir = reg.dir();
    let registry = p.registry.unwrap_or_else(|| agents::REGISTRY.to_owned());
    let (exe, at) = (exe.to_string_lossy(), dir.to_string_lossy());
    let cmd = [
        exe.as_ref(),
        "--dir",
        at.as_ref(),
        "agents",
        "add",
        &p.id,
        "--registry",
        &registry,
        "--update",
    ];
    let run = RunParams {
        name: Some(name.clone()),
        cmd: cmd.map(str::to_owned).into(),
        cwd: dir.clone(),
        ..RunParams::default()
    };
    let info = reg.run(run, &cx.session.source)?;
    if let Some(term) = reg.fresh(&name) {
        crate::serve::watch(cx.registry, term);
    }
    json(&info)
}
