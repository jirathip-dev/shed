use std::ffi::{OsStr, OsString};
use std::fs::File;
use std::io;
use std::os::fd::OwnedFd;
use std::os::unix::net::UnixStream;
use std::process::{Child, ExitStatus, Stdio};
use std::time::Duration;

use rustix::process::Signal;
use tokio::sync::watch;

use super::{one_at_a_time, stand};
use crate::host;

const REAP: Duration = Duration::from_millis(1);

/// A program at the other end of a socket: a process, or a thread that stands in for one.
pub enum Over {
    Process(Child),
    Thread(i32, watch::Receiver<Option<ExitStatus>>),
}

impl Over {
    pub(super) fn id(&self) -> i32 {
        match self {
            Self::Process(child) => i32::try_from(child.id()).unwrap_or_default(),
            Self::Thread(pid, _) => *pid,
        }
    }

    pub(super) fn try_wait(&mut self) -> io::Result<Option<ExitStatus>> {
        match self {
            Self::Process(child) => child.try_wait(),
            Self::Thread(_, exit) => Ok(*exit.borrow()),
        }
    }

    pub fn kill(&mut self) {
        match self {
            Self::Process(child) => {
                child.kill().ok();
            }
            Self::Thread(pid, _) => stand::signal(*pid, false, Signal::KILL),
        }
    }

    pub fn runs(&mut self) -> bool {
        matches!(self.try_wait(), Ok(None))
    }

    pub fn wait(&mut self) {
        match self {
            Self::Process(child) => {
                child.wait().ok();
            }
            Self::Thread(_, exit) => {
                while exit.borrow().is_none() {
                    std::thread::park_timeout(REAP);
                }
            }
        }
    }
}

pub fn over<A: AsRef<OsStr>>(
    program: &str,
    args: impl IntoIterator<Item = A>,
    fd: OwnedFd,
    stderr: Option<OwnedFd>,
) -> io::Result<Over> {
    let args: Vec<OsString> = args.into_iter().map(|a| a.as_ref().to_owned()).collect();
    if let Some(program) = stand::called(program, &args, []) {
        let (line, stderr) = (UnixStream::from(fd), stderr.map(File::from));
        let pid = program.start(host::cwd()?, line, stderr, stand::As::Child)?;
        let exit = stand::exit(pid).ok_or(io::ErrorKind::NotFound)?;
        return Ok(Over::Thread(pid, exit));
    }
    let mut command = super::command(program, None);
    command
        .args(args)
        .stdin(Stdio::from(fd.try_clone()?))
        .stdout(Stdio::from(fd));
    if let Some(stderr) = stderr {
        command.stderr(stderr);
    }
    let child = one_at_a_time(|| command.spawn())?;
    let child = Over::Process(child);
    stand::real(child.id());
    Ok(child)
}

#[cfg(test)]
mod tests {
    use std::io::{Read as _, Write as _};
    use std::sync::Arc;

    use super::super::{Run, stand_in};
    use super::*;

    #[test]
    fn a_stand_in_runs_on_its_host_alone_and_a_kill_ends_its_line() {
        let host = || Some(host::Host::new([].into(), ("".into(), "/".into()), None));
        let (one, two) = (host(), host());
        let gone = || {
            let (_ours, theirs) = UnixStream::pair().unwrap();
            over("no-such-program", ["x"], theirs.into(), None).is_err()
        };
        host::within(one, || {
            let echo = |mut run: Run| {
                let said = run.args.join(" ");
                run.line.write_all(said.as_bytes()).unwrap();
                assert_eq!(run.line.read(&mut [0]).unwrap(), 0);
                assert!(run.killed.get());
                0
            };
            stand_in("no-such-program", Arc::new(echo));
            let (mut ours, theirs) = UnixStream::pair().unwrap();
            let mut ran = over("no-such-program", ["a", "b"], theirs.into(), None).unwrap();
            let mut said = [0; 3];
            ours.read_exact(&mut said).unwrap();
            assert_eq!(&said, b"a b");
            assert!(ran.runs());
            ran.kill();
            ran.wait();
            assert!(!ran.runs());
            stand_in("no-such-program", Arc::new(|_| 0));
            let (mut ours, theirs) = UnixStream::pair().unwrap();
            let _ran = over("no-such-program", ["a"], theirs.into(), None).unwrap();
            assert_eq!(ours.read(&mut [0]).unwrap(), 0, "its end closes the line");
        });
        assert!(host::within(two, gone) && gone(), "no other host has it");
    }
}
