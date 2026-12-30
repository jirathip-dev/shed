mod antigravity;
mod autostart;
mod codex;
mod doctor;
mod drift;
mod install;
mod login_share;
mod manager;

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use crate::common::Shed;
use crate::{SHED, ctl};

fn shed(home: &Path, args: &[&str]) -> Output {
    shed_with(home, args, &[])
}

fn shed_with(home: &Path, args: &[&str], env: &[(&str, &str)]) -> Output {
    command(home, args, env).output().expect("shed runs")
}

const CI_TEMP: &str = "/private/var/folders/zz/zyxwvutsrqponmlkjihgfedcba0987/T";
const SOCKET_MAX: usize = 103;

fn fits_on_ci(home: &str) -> bool {
    let name = home.trim_end_matches(|c: char| c.is_ascii_digit());
    let socket = format!("{CI_TEMP}/{name}99999/.local/state/shed/shed.sock");
    socket.len() <= SOCKET_MAX
}

#[test]
fn bug_914_a_home_too_long_for_a_ci_runner_s_socket_path_is_refused_on_every_host() {
    for (home, fits) in [
        ("shed-nt-1", true),
        ("shed-seven77-12345", true),
        ("shed-no-tools-1", false),
        ("shed-no-tools-12345", false),
    ] {
        assert_eq!(fits_on_ci(home), fits, "{home}");
    }
}

fn command(home: &Path, args: &[&str], env: &[(&str, &str)]) -> Shed {
    let name = home.file_name().and_then(|n| n.to_str()).expect("a name");
    assert!(
        !args.contains(&"--autostart") || fits_on_ci(name),
        "{name}: give this test's temp_dir a shorter name, a CI Mac cannot bind its socket"
    );
    let bin = home.join("fake-bin");
    let then = "case \"$1 $CTL_STATE\" in 'print inactive') exit 3; esac\n\
                case \"$*\" in *\" show \"*) printf 'ActiveState=%s\\n\\n' \"${CTL_STATE:-active}\" \"${CTL_STATE:-active}\"; esac\n\
                case \"$1$CTL_PROGRAM\" in print/*) echo \"program = $CTL_PROGRAM\"; esac\n\
                case \"$*\" in *\" start \"*|kickstart*) \"$SHED_BIN\" serve </dev/null >/dev/null 2>&1 & esac\n";
    ctl::fake(&bin, then);
    let mut shed = Shed::new(SHED);
    shed.env("HOME", home)
        .env("XDG_RUNTIME_DIR", home)
        .env("SHED_BIN", SHED)
        .env("SHELL", "/bin/sh")
        .env(ctl::TOOLS, bin)
        .env_remove("SHED")
        .env_remove("SHED_SOCKET")
        .env_remove("XDG_STATE_HOME")
        .env_remove("XDG_CONFIG_HOME")
        .envs(env.iter().copied())
        .args(args);
    shed
}

fn ctl_log(home: &Path) -> String {
    ctl::log(&home.join("fake-bin"))
}

fn text(out: &Output) -> String {
    String::from_utf8_lossy(&out.stdout).into_owned() + &String::from_utf8_lossy(&out.stderr)
}

fn job_file(home: &Path) -> PathBuf {
    if cfg!(target_os = "macos") {
        home.join("Library/LaunchAgents/dev.shed.serve.plist")
    } else {
        home.join(".config/systemd/user/dev.shed.serve.service")
    }
}

fn uid() -> String {
    let uid = Command::new("id").arg("-u").output().expect("id -u").stdout;
    String::from_utf8_lossy(&uid).trim().to_owned()
}

fn unaged(ls: &str) -> String {
    let field = |f| if str::ends_with(f, " ago") { "ago" } else { f };
    ls.split("  ").map(field).collect::<Vec<_>>().join("  ")
}
