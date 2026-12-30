use std::collections::BTreeMap;
use std::ffi::{OsStr, OsString};
use std::fs::File;
use std::io;
use std::os::fd::{AsFd as _, OwnedFd};
use std::os::unix::net::UnixStream;
use std::os::unix::process::{CommandExt as _, ExitStatusExt as _};
use std::path::Path;
use std::process::{Output, Stdio};
use std::time::Duration;

use tokio::io::{AsyncRead, AsyncReadExt as _, AsyncWriteExt as _};

pub use std::process::{Child, ExitCode, ExitStatus};

pub mod held;
mod over;
mod piped;
pub(crate) mod stand;
mod start;
pub mod sync;

pub use over::{Over, over};
pub use piped::{Input, Output as Outlet, Piped, piped};
pub use stand::{Child as Started, Killed, Run, Stand, Takes, Woke, stand_in, stand_in_for};
pub(crate) use start::one_at_a_time;
use start::{command, vars};

const BUSY: Duration = Duration::from_secs(2);

pub fn output<A: AsRef<OsStr>>(
    program: impl AsRef<OsStr>,
    args: impl IntoIterator<Item = A>,
    envs: &[(&str, &str)],
) -> io::Result<Output> {
    let (program, args) = (program.as_ref(), args.into_iter().collect::<Vec<_>>());
    let set = envs.iter().map(|(k, v)| (k.into(), v.into()));
    if let Some(program) = stand::called(program, &args, set) {
        return sync::whole(program);
    }
    let path = envs.iter().rfind(|(k, _)| *k == "PATH");
    let mut command = command(program, path.map(|(_, v)| OsStr::new(v)));
    command
        .args(args)
        .envs(envs.iter().copied())
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let mut run = || one_at_a_time(|| command.spawn())?.wait_with_output();
    let mut ran = run();
    crate::clock::poll(BUSY, || {
        let busy = matches!(&ran, Err(e) if e.kind() == io::ErrorKind::ExecutableFileBusy);
        if busy {
            ran = run();
        }
        !busy
    });
    ran
}

pub fn detached<A: AsRef<OsStr>>(
    program: &Path,
    args: impl IntoIterator<Item = A>,
) -> io::Result<Child> {
    let mut command = command(program, None);
    command
        .args(args)
        .process_group(0)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    one_at_a_time(|| command.spawn())
}

pub async fn exec(
    cmd: &[String],
    cwd: &Path,
    env: &BTreeMap<String, String>,
    stdin: Vec<u8>,
    timeout: Duration,
    limit: u64,
) -> io::Result<(ExitStatus, Vec<u8>, Vec<u8>)> {
    let mut held = held::held(cmd, cwd, env, true)?;
    let child = &mut held.child;
    let (input, out, err) = (child.stdin.take(), child.stdout.take(), child.stderr.take());
    let feed = async move {
        if let Some(mut pipe) = input {
            pipe.write_all(&stdin).await.ok();
        }
    };
    let ran = async {
        let status = held.child.wait().await;
        drop(held);
        status
    };
    let all = async { tokio::join!(feed, capture(out, limit), capture(err, limit), ran) };
    let done = crate::clock::timeout(timeout, all).await;
    let ((), stdout, stderr, status) = done.map_err(|_| io::ErrorKind::TimedOut)?;
    Ok((status?, stdout?, stderr?))
}

async fn capture(pipe: Option<impl AsyncRead + Unpin>, limit: u64) -> io::Result<Vec<u8>> {
    let mut bytes = Vec::new();
    if let Some(pipe) = pipe {
        let mut pipe = pipe.take(limit.saturating_add(1));
        pipe.read_to_end(&mut bytes).await?;
    }
    Ok(bytes)
}

pub(crate) fn pty<S, K, V>(
    program: &S,
    args: &[S],
    cwd: &Path,
    env: impl IntoIterator<Item = (K, V)>,
    pts: pty_process::blocking::Pts,
    stderr: Option<OwnedFd>,
) -> pty_process::Result<u32>
where
    S: AsRef<OsStr>,
    K: AsRef<OsStr>,
    V: AsRef<OsStr>,
{
    let env = env.into_iter();
    let env = env.map(|(k, v)| (k.as_ref().to_owned(), v.as_ref().to_owned()));
    let term = ("TERM".into(), "xterm-256color".into());
    let env: Vec<(OsString, OsString)> = [term].into_iter().chain(env).collect();
    let mut command = pty_process::blocking::Command::new(program);
    if let Some(mut vars) = vars() {
        command = command.env_clear().envs(&vars);
        vars.extend(env.iter().cloned());
        let cmd = [program].into_iter().chain(args);
        let cmd = cmd.map(|a| a.as_ref().to_owned()).collect();
        if let Some(program) = stand::found(cmd, vars) {
            let line = UnixStream::from(pts.as_fd().try_clone_to_owned()?);
            let pid = program.start(
                cwd.to_owned(),
                line,
                stderr.map(File::from),
                stand::As::Terminal,
            )?;
            return Ok(pid.unsigned_abs());
        }
    }
    let command = command.args(args).current_dir(cwd).envs(env);
    let child = one_at_a_time(|| match stderr {
        Some(fd) => command.stderr(fd).spawn(pts),
        None => command.spawn(pts),
    });
    let child = child?.id();
    stand::real(child.cast_signed());
    Ok(child)
}

/// Replaces this process with `program` and `args`, its stdin `stdin`; returns only when it could not.
#[must_use]
pub fn replace<A: AsRef<OsStr>>(program: &Path, args: &[A], stdin: OwnedFd) -> io::Error {
    command(program, None).args(args).stdin(stdin).exec()
}

/// This process's id.
#[must_use]
pub fn pid() -> u32 {
    std::process::id()
}

/// Runs `cmd` as a child on this process's stdin, stdout and stderr; its exit code, or 128 + the signal that ended it.
pub fn child(cmd: &[String]) -> io::Result<i32> {
    let (program, args) = cmd.split_first().ok_or(io::ErrorKind::InvalidInput)?;
    let mut command = command(program, None);
    command.args(args);
    let status = one_at_a_time(|| command.spawn())?.wait()?;
    let signal = status.signal().map(|s| s.saturating_add(128));
    Ok(status.code().or(signal).unwrap_or(1))
}
