use std::collections::BTreeMap;
use std::ffi::OsStr;
use std::io;
use std::path::Path;
use std::process::Stdio;

use rustix::process::{Pid, Signal, kill_process_group};

use super::one_at_a_time;

/// A process in a group of its own: dropping it ends the whole group.
pub struct Held {
    /// The process, its stdin and stdout piped.
    pub child: tokio::process::Child,
    group: Option<Pid>,
}

impl Drop for Held {
    fn drop(&mut self) {
        if let Some(group) = self.group {
            kill_process_group(group, Signal::KILL).ok();
        }
    }
}

pub fn held(
    cmd: &[String],
    cwd: &Path,
    env: &BTreeMap<String, String>,
    capture: bool,
) -> io::Result<Held> {
    let (program, args) = cmd.split_first().ok_or(io::ErrorKind::InvalidInput)?;
    let path = env.get("PATH").map(OsStr::new);
    let mut command = tokio::process::Command::from(super::command(program, path));
    command
        .args(args)
        .current_dir(cwd)
        .envs(env)
        .process_group(0)
        .kill_on_drop(true)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(if capture {
            Stdio::piped()
        } else {
            Stdio::inherit()
        });
    let child = one_at_a_time(|| command.spawn())?;
    let group = child
        .id()
        .and_then(|id| crate::proctree::terminal_pid(i32::try_from(id).ok()?));
    Ok(Held { child, group })
}
