use std::os::unix::process::ExitStatusExt as _;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::time::Duration;

use crate::call::{Call, Reply, blocking, io_error, json};
use crate::proto::{self, ErrorCode, ExecParams, ExecResult, RpcError};
use crate::{lock, runner};

static NEXT: AtomicU64 = AtomicU64::new(1);

struct SandboxGuard {
    state: PathBuf,
    name: String,
}

impl Drop for SandboxGuard {
    fn drop(&mut self) {
        crate::sandbox::remove(&self.state, &self.name);
    }
}

pub(super) async fn call(cx: &mut Call<'_>) -> Reply {
    let p: ExecParams = cx.params()?;
    let timeout = p
        .timeout
        .map_or(Ok(Duration::MAX), Duration::try_from_secs_f64);
    let timeout = timeout.map_err(|e| RpcError::new(ErrorCode::InvalidParams, e))?;
    let cwd = p.cwd.unwrap_or_else(|| PathBuf::from("."));
    let (mut cmd, mut env, name) = (p.cmd, p.env, format!("exec-{}", NEXT.fetch_add(1, Relaxed)));
    let lease = match &p.slot {
        Some(slot) => {
            let held = Arc::clone(&lock(cx.registry).slots);
            cx.session.in_line.store(true, Relaxed);
            let taken = held.take(slot).await;
            cx.session.in_line.store(false, Relaxed);
            match taken {
                (Some(lease), _) => Some(lease),
                (None, waited) => {
                    let late = format!("no {} slot within {waited} s; nothing ran", slot.kind);
                    return Err(io_error(late));
                }
            }
        }
        None => None,
    };
    let state = lock(cx.registry).path.clone();
    let mut guard = None;
    if let Some(sandbox) = &p.sandbox {
        let wrap = lock(cx.registry).sandbox(&name, sandbox, None, &[])?;
        guard = Some(SandboxGuard { state, name });
        cmd = wrap.around(&cmd);
        env.extend(wrap.env);
    }
    let ran = runner::exec(&cmd, &cwd, &env, p.stdin, timeout, proto::REPLY_LIMIT).await;
    drop((guard, lease));
    let (status, stdout, stderr) = ran.map_err(io_error)?;
    crate::files::within_limit(stdout.len() + stderr.len()).map_err(io_error)?;
    let signal = status.signal().map(|s| s.saturating_add(128));
    let code = status.code().or(signal).unwrap_or(1);
    blocking(move || {
        json(&ExecResult {
            code,
            stdout,
            stderr,
        })
    })
    .await?
}
