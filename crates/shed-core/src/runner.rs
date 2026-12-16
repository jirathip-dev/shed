use std::collections::BTreeMap;
use std::ffi::OsStr;
use std::io;
use std::os::fd::OwnedFd;
use std::os::unix::process::{CommandExt as _, ExitStatusExt as _};
use std::path::Path;
use std::process::{Command, Output, Stdio};
use std::time::Duration;

use tokio::io::{AsyncRead, AsyncReadExt as _, AsyncWriteExt as _};

pub use std::process::{Child, ExitCode, ExitStatus};

pub mod held;

pub fn output<A: AsRef<OsStr>>(
    program: impl AsRef<OsStr>,
    args: impl IntoIterator<Item = A>,
    envs: &[(&str, &str)],
) -> io::Result<Output> {
    Command::new(program)
        .args(args)
        .envs(envs.iter().copied())
        .output()
}

pub fn detached<A: AsRef<OsStr>>(
    program: &Path,
    args: impl IntoIterator<Item = A>,
) -> io::Result<Child> {
    Command::new(program)
        .args(args)
        .process_group(0)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
}

pub fn over<A: AsRef<OsStr>>(
    program: &str,
    args: impl IntoIterator<Item = A>,
    fd: OwnedFd,
    stderr: Option<OwnedFd>,
) -> io::Result<Child> {
    let mut command = Command::new(program);
    command
        .args(args)
        .stdin(Stdio::from(fd.try_clone()?))
        .stdout(Stdio::from(fd));
    if let Some(stderr) = stderr {
        command.stderr(stderr);
    }
    command.spawn()
}

pub fn piped<A: AsRef<OsStr>>(
    program: &str,
    args: impl IntoIterator<Item = A>,
    cwd: &Path,
    (unset, set): (&[&str], &BTreeMap<String, String>),
) -> io::Result<tokio::process::Child> {
    let mut command = tokio::process::Command::new(program);
    for name in unset {
        command.env_remove(name);
    }
    command
        .envs(set)
        .args(args)
        .current_dir(cwd)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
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
    let done = tokio::time::timeout(timeout, all).await;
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
) -> pty_process::Result<Child>
where
    S: AsRef<OsStr>,
    K: AsRef<OsStr>,
    V: AsRef<OsStr>,
{
    let command = pty_process::blocking::Command::new(program)
        .args(args)
        .current_dir(cwd)
        .env("TERM", "xterm-256color")
        .envs(env);
    match stderr {
        Some(fd) => command.stderr(fd).spawn(pts),
        None => command.spawn(pts),
    }
}

/// Replaces this process with `program` and `args`, its stdin `stdin`; returns only when it could not.
#[must_use]
pub fn replace<A: AsRef<OsStr>>(program: &Path, args: &[A], stdin: OwnedFd) -> io::Error {
    Command::new(program).args(args).stdin(stdin).exec()
}

/// This process's id.
#[must_use]
pub fn pid() -> u32 {
    std::process::id()
}

/// Runs `cmd` as a child on this process's stdin, stdout and stderr; its exit code, or 128 + the signal that ended it.
pub fn child(cmd: &[String]) -> io::Result<i32> {
    let (program, args) = cmd.split_first().ok_or(io::ErrorKind::InvalidInput)?;
    let status = Command::new(program).args(args).status()?;
    let signal = status.signal().map(|s| s.saturating_add(128));
    Ok(status.code().or(signal).unwrap_or(1))
}
