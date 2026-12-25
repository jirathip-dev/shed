use std::ffi::OsStr;
use std::io::{self, Read};
use std::os::unix::process::CommandExt as _;
use std::path::Path;
use std::process::{Output, Stdio};
use std::thread;
use std::time::Duration;

use rustix::process::{Pid, Signal, kill_process_group};

use crate::clock;

const POLL: Duration = Duration::from_millis(20);

/// Runs `program` with `args`, optional `cwd`, and `envs` in its own process group, killing the group after `limit`.
pub fn run_timeout<A: AsRef<OsStr>>(
    program: impl AsRef<OsStr>,
    args: impl IntoIterator<Item = A>,
    cwd: Option<&Path>,
    envs: &[(&str, &str)],
    limit: Duration,
) -> io::Result<Output> {
    let path = envs.iter().rfind(|(k, _)| *k == "PATH");
    let mut cmd = super::command(program, path.map(|(_, v)| OsStr::new(v)));
    cmd.args(args)
        .envs(envs.iter().copied())
        .process_group(0)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    if let Some(dir) = cwd {
        cmd.current_dir(dir);
    }
    let mut child = cmd.spawn()?;
    let stdout = drain(child.stdout.take());
    let stderr = drain(child.stderr.take());
    let until = clock::now() + limit;
    let status = loop {
        if let Some(status) = child.try_wait()? {
            break Some(status);
        }
        if clock::now() >= until {
            break None;
        }
        clock::sleep(POLL);
    };
    kill_process_group(Pid::from_child(&child), Signal::KILL).ok();
    let Some(status) = status else {
        drop(child.wait());
        return Err(io::Error::new(
            io::ErrorKind::TimedOut,
            format!("timed out after {}s", limit.as_secs()),
        ));
    };
    let read = |pipe: thread::JoinHandle<Vec<u8>>| pipe.join().unwrap_or_default();
    Ok(Output {
        status,
        stdout: read(stdout),
        stderr: read(stderr),
    })
}

fn drain<R: Read + Send + 'static>(pipe: Option<R>) -> thread::JoinHandle<Vec<u8>> {
    thread::spawn(move || {
        let mut bytes = Vec::new();
        if let Some(mut pipe) = pipe {
            drop(pipe.read_to_end(&mut bytes));
        }
        bytes
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::clock::Hands;
    use crate::host::{self, Host};

    #[test]
    fn a_limit_holds_on_a_clock_that_was_moved() {
        let hands = Hands::default();
        hands.advance(Duration::from_mins(2));
        let host = Host::new([].into(), ("".into(), "/".into()), Some(hands));
        let started = clock::now();
        let ran = host::within(Some(host), || {
            run_timeout("/bin/sleep", ["30"], None, &[], Duration::from_millis(50))
        });
        assert_eq!(ran.unwrap_err().kind(), io::ErrorKind::TimedOut);
        assert!(started.elapsed() < Duration::from_secs(20));
    }
}
