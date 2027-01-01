use std::collections::BTreeMap;
use std::ffi::{OsStr, OsString};
use std::os::unix::ffi::OsStrExt as _;
use std::os::unix::fs::PermissionsExt as _;
use std::os::unix::process::CommandExt as _;
use std::path::PathBuf;
use std::process::Command;
use std::sync::Mutex;

static STARTING: Mutex<()> = Mutex::new(());

/// Runs `start` while no other thread starts a program: on macOS one started beside it can keep its pipes open.
pub fn one_at_a_time<T>(start: impl FnOnce() -> T) -> T {
    let _held = crate::lock(&STARTING);
    start()
}

pub(super) fn vars() -> Option<BTreeMap<OsString, OsString>> {
    Some(crate::host::given()?.vars().clone())
}

fn on(path: &OsStr, program: &OsStr) -> Option<PathBuf> {
    if program.as_bytes().contains(&b'/') {
        return None;
    }
    let runs = |file: &PathBuf| {
        let meta = file.metadata();
        meta.is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
    };
    let dirs = std::env::split_paths(path).take_while(|d| d.is_absolute());
    dirs.map(|d| d.join(program)).find(runs)
}

pub(super) fn command(program: impl AsRef<OsStr>, path: Option<&OsStr>) -> Command {
    let (program, vars) = (program.as_ref(), vars());
    let own = || Some(vars.as_ref()?.get(OsStr::new("PATH"))?.as_os_str());
    let mut command = match path.or_else(own).and_then(|p| on(p, program)) {
        Some(file) => {
            let mut command = Command::new(file);
            command.arg0(program);
            command
        }
        None => Command::new(program),
    };
    if let Some(vars) = vars {
        command.env_clear().envs(vars);
    }
    command
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;
    use std::fs::File;
    use std::path::Path;
    use std::sync::mpsc::channel;
    use std::time::Duration;

    use super::super::{detached, held, output, piped, sync};
    use super::*;

    #[test]
    fn a_bare_name_is_found_on_the_path_the_program_gets_so_its_start_copies_no_memory() {
        let path = Some(OsStr::new("/nowhere:/bin:/usr/bin"));
        let mut sh = command("sh", path);
        assert_eq!(sh.get_program(), "/bin/sh");
        let said = sh.args(["-c", "echo $0"]).output().unwrap().stdout;
        assert_eq!(said, b"sh\n", "it still gets the name it was called by");
        for (program, path) in [("sh", "bin:/bin"), ("./sh", "/bin"), ("no-such", "/bin")] {
            let left = command(program, Some(OsStr::new(path)));
            assert_eq!(left.get_program(), program, "left to the system on {path}");
        }
    }

    #[test]
    fn a_program_another_thread_s_child_still_holds_open_is_started_once_it_lets_go() {
        use std::io::Write as _;

        let file = std::env::temp_dir().join(format!("shed-busy-{}", std::process::id()));
        let mut open = File::create(&file).unwrap();
        open.write_all(b"#!/bin/sh\necho ran\n").unwrap();
        let mode = std::fs::Permissions::from_mode(0o755);
        std::fs::set_permissions(&file, mode).unwrap();
        let lets_go = std::thread::spawn(move || {
            crate::clock::sleep(Duration::from_millis(100));
            drop(open);
        });
        let ran = output(&file, [""; 0], &[]);
        std::fs::remove_file(&file).unwrap();
        lets_go.join().unwrap();
        assert_eq!(ran.unwrap().stdout, b"ran\n");
    }
    #[test]
    fn no_program_starts_while_another_s_pipes_are_made() {
        type Start = fn() -> bool;
        let starts: [(&str, Start); 6] = [
            ("output", || output("true", [""; 0], &[]).is_ok()),
            ("detached", || {
                detached(Path::new("/usr/bin/true"), [""; 0]).is_ok_and(|mut c| c.wait().is_ok())
            }),
            ("run_timeout", || {
                sync::run_timeout("true", [""; 0], None, &[], Duration::from_mins(1)).is_ok()
            }),
            ("talk_timeout", || {
                let limit = Duration::from_mins(1);
                sync::talk_timeout("true", [""; 0], None, &[], limit, |_, _| ()).is_ok()
            }),
            ("held", || {
                held::held(&["true".into()], Path::new("/"), &BTreeMap::new(), true).is_ok()
            }),
            ("piped", || {
                let at = (Path::new("/"), (&[][..], &BTreeMap::new()));
                piped("true", [""; 0], at.0, at.1).is_ok()
            }),
        ];
        let runtime = tokio::runtime::Runtime::new().unwrap();
        for (name, start) in starts {
            let (tx, rx) = channel();
            let on = runtime.handle().clone();
            let early = one_at_a_time(|| {
                std::thread::spawn(move || {
                    let _on = on.enter();
                    tx.send(start()).ok();
                });
                rx.recv_timeout(Duration::from_millis(50))
            });
            assert!(early.is_err(), "{name} did not wait");
            assert_eq!(rx.recv(), Ok(true), "{name}");
        }
    }
}
