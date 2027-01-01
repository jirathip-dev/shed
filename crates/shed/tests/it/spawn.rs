use std::ffi::OsStr;
use std::io;
use std::os::unix::process::CommandExt as _;
use std::path::Path;
use std::process::{Child, Command, ExitStatus, Output, Stdio};

use shed_host::runner::one_at_a_time;

/// `std::process::Command`, started under the lock shed's own programs start under.
pub struct Program {
    command: Command,
    set: [bool; 3],
}

impl std::fmt::Debug for Program {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.command.fmt(f)
    }
}

impl Program {
    pub fn new(program: impl AsRef<OsStr>) -> Self {
        let command = Command::new(program);
        let set = [false; 3];
        Self { command, set }
    }

    pub fn arg(&mut self, arg: impl AsRef<OsStr>) -> &mut Self {
        self.command.arg(arg);
        self
    }

    pub fn args<A: AsRef<OsStr>>(&mut self, args: impl IntoIterator<Item = A>) -> &mut Self {
        self.command.args(args);
        self
    }

    pub fn env(&mut self, key: impl AsRef<OsStr>, value: impl AsRef<OsStr>) -> &mut Self {
        self.command.env(key, value);
        self
    }

    pub fn envs<K: AsRef<OsStr>, V: AsRef<OsStr>>(
        &mut self,
        vars: impl IntoIterator<Item = (K, V)>,
    ) -> &mut Self {
        self.command.envs(vars);
        self
    }

    pub fn env_remove(&mut self, key: impl AsRef<OsStr>) -> &mut Self {
        self.command.env_remove(key);
        self
    }

    pub fn env_clear(&mut self) -> &mut Self {
        self.command.env_clear();
        self
    }

    pub fn current_dir(&mut self, dir: impl AsRef<Path>) -> &mut Self {
        self.command.current_dir(dir);
        self
    }

    pub fn process_group(&mut self, group: i32) -> &mut Self {
        self.command.process_group(group);
        self
    }

    pub fn stdin(&mut self, to: impl Into<Stdio>) -> &mut Self {
        self.set[0] = true;
        self.command.stdin(to);
        self
    }

    pub fn stdout(&mut self, to: impl Into<Stdio>) -> &mut Self {
        self.set[1] = true;
        self.command.stdout(to);
        self
    }

    pub fn stderr(&mut self, to: impl Into<Stdio>) -> &mut Self {
        self.set[2] = true;
        self.command.stderr(to);
        self
    }

    pub fn spawn(&mut self) -> io::Result<Child> {
        one_at_a_time(|| self.command.spawn())
    }

    pub fn status(&mut self) -> io::Result<ExitStatus> {
        self.spawn()?.wait()
    }

    pub fn output(&mut self) -> io::Result<Output> {
        let [stdin, stdout, stderr] = self.set;
        if !stdin {
            self.stdin(Stdio::null());
        }
        if !stdout {
            self.stdout(Stdio::piped());
        }
        if !stderr {
            self.stderr(Stdio::piped());
        }
        self.spawn()?.wait_with_output()
    }
}

#[test]
fn a_program_starts_only_once_no_other_is_being_started() {
    let (tx, rx) = std::sync::mpsc::channel();
    let early = one_at_a_time(|| {
        for start in [
            |p: &mut Program| p.output().map(|o| o.status),
            |p: &mut Program| p.status(),
            |p: &mut Program| p.spawn()?.wait(),
        ] {
            let tx = tx.clone();
            std::thread::spawn(move || tx.send(start(&mut Program::new("true"))));
        }
        rx.recv_timeout(std::time::Duration::from_millis(300))
    });
    assert!(early.is_err(), "started beside another: {early:?}");
    for _ in 0..3 {
        let ran = rx.recv_timeout(shed_host::clock::PATIENCE);
        assert!(ran.expect("it starts then").expect("true runs").success());
    }
}
