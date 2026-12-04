use crate::agents;
use crate::call::{Call, Reply, json};
use crate::proto::{AgentsInstall, ErrorCode, RpcError, RunParams, State};

pub(super) fn call(cx: &mut Call<'_>) -> Reply {
    if cx.session.link {
        let why = "agents.install runs installers on the host: local-socket clients only";
        return Err(RpcError::new(ErrorCode::LocalOnly, why));
    }
    let p: AgentsInstall = cx.params()?;
    if !agents::safe(&p.id) {
        let why = format!("bad agent id {:?}", p.id);
        return Err(RpcError::new(ErrorCode::InvalidParams, why));
    }
    let name = format!("agents-install-{}", p.id);
    let mut reg = cx.reg()?;
    match reg.get(&name) {
        Ok(info) if info.state == State::Running => return json(&info),
        Ok(_) => reg.rm(&name)?.1(),
        Err(_) => {}
    }
    let exe = std::env::current_exe().map_err(|e| RpcError::new(ErrorCode::Internal, e))?;
    let dir = reg.path.parent().map(std::path::Path::to_path_buf).unwrap_or_default();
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
        crate::serve::watch(cx.registry, name, term);
    }
    json(&info)
}
