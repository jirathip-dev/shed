use std::collections::BTreeMap;
use std::ffi::OsStr;
use std::io;
use std::path::Path;
use std::process::Stdio;

use super::piped::{self, Piped};
use super::stand;

/// A program in a group of its own: dropping it ends the whole group.
pub struct Held {
    /// The program, its input and output piped.
    pub child: Piped,
    group: Option<i32>,
}

impl Held {
    fn of(child: Piped) -> Self {
        let group = child.id().and_then(|id| i32::try_from(id).ok());
        Self { child, group }
    }
}

impl Drop for Held {
    fn drop(&mut self) {
        if let Some(group) = self.group {
            crate::proctree::kill_group(group);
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
    let set = env.iter().map(|(k, v)| (k.into(), v.into()));
    if let Some(program) = stand::called(program, args, set) {
        let mut child = piped::thread(program, cwd, stand::As::Leader)?;
        child.stderr = child.stderr.filter(|_| capture);
        return Ok(Held::of(child));
    }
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
    piped::process(command).map(Held::of)
}
