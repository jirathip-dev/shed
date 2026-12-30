use std::ffi::OsStr;
use std::io::{self, BufRead, BufReader, Read, Write};
use std::os::unix::process::CommandExt as _;
use std::path::Path;
use std::process::{Child, ExitStatus, Output, Stdio};
use std::thread;
use std::time::Duration;

use rustix::process::{Pid, Signal, kill_process_group};

use super::one_at_a_time;
use crate::clock;

const SOON: Duration = Duration::from_millis(1);
const POLL: Duration = Duration::from_millis(20);

/// Runs `program` with `args`, optional `cwd`, and `envs` in its own process group, killing the group after `limit`.
pub fn run_timeout<A: AsRef<OsStr>>(
    program: impl AsRef<OsStr>,
    args: impl IntoIterator<Item = A>,
    cwd: Option<&Path>,
    envs: &[(&str, &str)],
    limit: Duration,
) -> io::Result<Output> {
    let mut child = start(program, args, cwd, envs, Stdio::null())?;
    let stdout = drain(child.stdout.take());
    let stderr = drain(child.stderr.take());
    let status = ended(&mut child, limit)?;
    Ok(Output {
        status,
        stdout: stdout.join().unwrap_or_default(),
        stderr: stderr.join().unwrap_or_default(),
    })
}

/// Runs `program` as [`run_timeout`] does while `talk` writes its input and reads its output; the input ends when `talk` does.
pub fn talk_timeout<A: AsRef<OsStr>, T>(
    program: impl AsRef<OsStr>,
    args: impl IntoIterator<Item = A>,
    cwd: Option<&Path>,
    envs: &[(&str, &str)],
    limit: Duration,
    talk: impl FnOnce(&mut dyn Write, &mut dyn BufRead) -> T,
) -> io::Result<(T, Output)> {
    let mut child = start(program, args, cwd, envs, Stdio::piped())?;
    let (input, output) = (child.stdin.take(), child.stdout.take());
    let stderr = drain(child.stderr.take());
    let (Some(mut input), Some(output)) = (input, output) else {
        return Err(io::ErrorKind::BrokenPipe.into());
    };
    let mut output = BufReader::new(output);
    thread::scope(|scope| {
        let status = scope.spawn(|| ended(&mut child, limit));
        let told = talk(&mut input, &mut output);
        drop(input);
        let mut stdout = Vec::new();
        output.read_to_end(&mut stdout)?;
        let status = status.join().map_err(|_| io::ErrorKind::Other)??;
        let stderr = stderr.join().unwrap_or_default();
        Ok((
            told,
            Output {
                status,
                stdout,
                stderr,
            },
        ))
    })
}

fn start<A: AsRef<OsStr>>(
    program: impl AsRef<OsStr>,
    args: impl IntoIterator<Item = A>,
    cwd: Option<&Path>,
    envs: &[(&str, &str)],
    stdin: Stdio,
) -> io::Result<Child> {
    let path = envs.iter().rfind(|(k, _)| *k == "PATH");
    let mut cmd = super::command(program, path.map(|(_, v)| OsStr::new(v)));
    cmd.args(args)
        .envs(envs.iter().copied())
        .process_group(0)
        .stdin(stdin)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    if let Some(dir) = cwd {
        cmd.current_dir(dir);
    }
    one_at_a_time(|| cmd.spawn())
}

fn ended(child: &mut Child, limit: Duration) -> io::Result<ExitStatus> {
    let (until, mut nap) = (clock::now() + limit, SOON);
    let status = loop {
        if let Some(status) = child.try_wait()? {
            break Some(status);
        }
        if clock::now() >= until {
            break None;
        }
        clock::sleep(nap);
        nap = (nap * 2).min(POLL);
    };
    kill_process_group(Pid::from_child(child), Signal::KILL).ok();
    status.ok_or_else(|| {
        drop(child.wait());
        let late = format!("timed out after {}s", limit.as_secs());
        io::Error::new(io::ErrorKind::TimedOut, late)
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

    #[test]
    fn a_talk_writes_and_reads_while_the_program_runs_and_ends_with_its_limit() {
        let ask = |script: &str, limit| {
            talk_timeout("/bin/sh", ["-c", script], None, &[], limit, |to, from| {
                let mut said = String::new();
                writeln!(to, "one").and_then(|()| from.read_line(&mut said).map(|_| said))
            })
        };
        let script = "read a; echo \"got $a\"; cat; echo rest; echo why >&2; exit 3";
        let (said, out) = ask(script, Duration::from_mins(1)).unwrap();
        assert_eq!(said.unwrap(), "got one\n");
        assert_eq!(
            (out.stdout, out.stderr),
            (b"rest\n".into(), b"why\n".into())
        );
        assert_eq!(out.status.code(), Some(3));

        let started = clock::now();
        let late = ask("exec sleep 30", Duration::from_millis(50));
        assert_eq!(late.unwrap_err().kind(), io::ErrorKind::TimedOut);
        assert!(started.elapsed() < Duration::from_secs(20));
    }
}
