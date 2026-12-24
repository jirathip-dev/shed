use std::collections::BTreeMap;
use std::ffi::{OsStr, OsString};
use std::fs::File;
use std::io;
use std::os::fd::OwnedFd;
use std::os::unix::net::UnixStream;
use std::path::Path;
use std::process::{ExitStatus, Stdio};

use tokio::io::{AsyncRead, AsyncWrite};
use tokio::sync::watch;

use super::stand;

/// The input of a [`Piped`] program.
pub type Input = Box<dyn AsyncWrite + Send + Unpin>;
/// An output of a [`Piped`] program.
pub type Output = Box<dyn AsyncRead + Send + Unpin>;

const PIPE: usize = 64 << 10;

enum Of {
    Process(tokio::process::Child),
    Thread(i32, watch::Receiver<Option<ExitStatus>>),
}

/// A program with its input and outputs piped: a process, or a thread that stands in for one.
pub struct Piped {
    pub stdin: Option<Input>,
    pub stdout: Option<Output>,
    pub stderr: Option<Output>,
    of: Of,
    _kept: Option<stand::Child>,
}

impl Piped {
    /// Its process id, until it is waited for.
    #[must_use]
    pub fn id(&self) -> Option<u32> {
        match &self.of {
            Of::Process(child) => child.id(),
            Of::Thread(pid, _) => u32::try_from(*pid).ok(),
        }
    }

    pub fn try_wait(&mut self) -> io::Result<Option<ExitStatus>> {
        match &mut self.of {
            Of::Process(child) => child.try_wait(),
            Of::Thread(_, exit) => Ok(*exit.borrow()),
        }
    }

    /// Closes its input and waits for its end.
    pub async fn wait(&mut self) -> io::Result<ExitStatus> {
        self.stdin = None;
        match &mut self.of {
            Of::Process(child) => child.wait().await,
            Of::Thread(_, exit) => {
                let exit = exit.wait_for(Option::is_some).await.map(|e| *e);
                exit.ok().flatten().ok_or(io::ErrorKind::BrokenPipe.into())
            }
        }
    }
}

fn thread(program: stand::Program, cwd: &Path) -> io::Result<Piped> {
    let ((ours, theirs), (said, says)) = (UnixStream::pair()?, UnixStream::pair()?);
    for end in [&ours, &theirs] {
        rustix::net::sockopt::set_socket_send_buffer_size(end, PIPE)?;
        rustix::net::sockopt::set_socket_recv_buffer_size(end, PIPE)?;
    }
    let says = File::from(OwnedFd::from(says));
    let pid = program.start(cwd.to_owned(), theirs, Some(says), false)?;
    let exit = stand::exit(pid).ok_or(io::ErrorKind::NotFound)?;
    let stream = |s: UnixStream| {
        s.set_nonblocking(true)?;
        tokio::net::UnixStream::from_std(s)
    };
    let (stdout, stdin) = stream(ours)?.into_split();
    Ok(Piped {
        stdin: Some(Box::new(stdin)),
        stdout: Some(Box::new(stdout)),
        stderr: Some(Box::new(stream(said)?)),
        of: Of::Thread(pid, exit),
        _kept: None,
    })
}

pub fn piped<A: AsRef<OsStr>>(
    program: &str,
    args: impl IntoIterator<Item = A>,
    cwd: &Path,
    (unset, set): (&[&str], &BTreeMap<String, String>),
) -> io::Result<Piped> {
    let args: Vec<OsString> = args.into_iter().map(|a| a.as_ref().to_owned()).collect();
    if let Some(mut vars) = super::vars() {
        vars.retain(|k, _| !unset.iter().any(|u| k == u));
        vars.extend(set.iter().map(|(k, v)| (k.into(), v.into())));
        let cmd = std::iter::once(program.into()).chain(args.iter().cloned());
        if let Some(program) = stand::found(cmd.collect(), vars) {
            return thread(program, cwd);
        }
    }
    let path = set.get("PATH").map(OsStr::new);
    let mut command = tokio::process::Command::from(super::command(program, path));
    for name in unset {
        command.env_remove(name);
    }
    let stands = crate::host::given().is_some_and(|h| h.pid().is_some());
    let mut child = command
        .envs(set)
        .args(args)
        .current_dir(cwd)
        .kill_on_drop(stands)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;
    let kept = stand::Child::of(child.id());
    Ok(Piped {
        stdin: child.stdin.take().map(|s| -> Input { Box::new(s) }),
        stdout: child.stdout.take().map(|s| -> Output { Box::new(s) }),
        stderr: child.stderr.take().map(|s| -> Output { Box::new(s) }),
        of: Of::Process(child),
        _kept: kept,
    })
}
