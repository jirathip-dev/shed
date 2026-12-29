use std::sync::Arc;

use crate::call::{Call, Reply, json};
use crate::cloud::{Reservation, Undo};
use crate::proto::{ErrorCode, RpcError, RunParams, TerminalInfo};
use crate::{Shared, lock};

pub(super) async fn call(cx: &mut Call<'_>) -> Reply {
    let p: RunParams = cx.params()?;
    if p.portable_from.is_some() && (cx.session.inside || cx.session.link) {
        return Err(RpcError::new(
            ErrorCode::InvalidParams,
            "portable_from requires a local client",
        ));
    }
    if p.cloud.is_some() {
        return on_vm(cx, p).await;
    }
    let mut reg = cx.reg()?;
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

async fn on_vm(cx: &mut Call<'_>, mut p: RunParams) -> Reply {
    let run = match p.id.take() {
        Some(run) => run,
        None => shed_accounts::keys::random_hex(8)?,
    };
    p.id = Some(run.clone());
    let (registry, source) = (Arc::clone(cx.registry), cx.session.source.clone());
    let started = tokio::spawn(async move { start(&registry, p, &run, &source).await });
    let info = started
        .await
        .map_err(|e| RpcError::new(ErrorCode::Internal, e))??;
    let mut reg = cx.reg()?;
    json(&reg.saved(info))
}

async fn start(
    registry: &Shared,
    mut p: RunParams,
    run: &str,
    source: &str,
) -> Result<TerminalInfo, RpcError> {
    let _turn = crate::cloud::turn(run).await;
    let same = {
        let mut reg = lock(registry);
        reg.refresh()?;
        reg.admit(&p)?
    };
    if let Some(info) = same {
        return Ok(info);
    }
    let _reserved = Reservation::of(registry, run);
    let prepared = crate::cloud::prepare_run(registry, &mut p, source).await?;
    let (ran, undo) = {
        let mut reg = lock(registry);
        let undo = Undo::of(prepared.as_ref(), &reg.path, run);
        let fresh = reg.refresh().map(drop);
        let ran = fresh.and_then(|()| reg.run_cloud(p, prepared, source, false));
        if let Some(term) = ran.as_ref().ok().and_then(|info| reg.fresh(&info.name)) {
            crate::serve::watch(registry, term);
        }
        (ran, undo)
    };
    if let Some(undo) = undo.and_then(|undo| undo.unless_on(&ran)) {
        undo.run().await;
    }
    ran
}
