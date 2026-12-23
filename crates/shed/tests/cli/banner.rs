use std::process::Command;

use shed_core::{Size, Terminal};
use shed_server::clock;
use shed_server::proto::LONG_VERSION;

use super::SHED;
use crate::common::temp_dir;

const TAGLINE: &str = "a shed out back for your agents";

fn on_a_tty(args: &[&str], no_color: &str, until: &str) -> String {
    let dir = temp_dir(&format!("banner-{}-{}", args[0], no_color.len()));
    let d = dir.to_str().expect("utf-8 dir");
    let held = ["sh", "-c", "\"$@\"; read held", "sh"];
    let cmd = [&held[..], &[SHED, "--dir", d], args].concat();
    let size = Size { rows: 24, cols: 80 };
    let env = [("TERM", "xterm"), ("NO_COLOR", no_color)];
    let tty = Terminal::spawn(&cmd, &dir, env, size).expect("shed in a pty");
    let shown = clock::poll(clock::PATIENCE, || tty.screen().contains(until));
    let screen = tty.screen();
    assert!(
        shown,
        "no {until} from {args:?}: {:?}, {screen}",
        tty.try_wait()
    );
    screen
}

#[test]
fn version_on_a_tty_prints_the_banner_above_the_version_line() {
    let version = format!("shed {LONG_VERSION}");
    let screen = on_a_tty(&["--version"], "", &version);
    let banner = screen.find(TAGLINE).expect("the banner");
    assert!(banner < screen.find(&version).expect("version"), "{screen}");
}

#[test]
fn version_piped_or_with_no_color_prints_only_the_version_line() {
    let piped = Command::new(SHED)
        .arg("--version")
        .output()
        .expect("shed runs");
    assert!(piped.status.success(), "{piped:?}");
    assert_eq!(
        String::from_utf8_lossy(&piped.stdout),
        format!("shed {LONG_VERSION}\n")
    );
    let version = format!("shed {LONG_VERSION}");
    let screen = on_a_tty(&["--version"], "1", &version);
    assert_eq!(screen.trim(), version);
}

#[test]
fn serve_on_a_tty_prints_the_banner_once_unless_no_color() {
    let screen = on_a_tty(&["serve"], "", "shed ready");
    assert_eq!(screen.matches(TAGLINE).count(), 1, "{screen}");
    assert!(screen.find(TAGLINE) < screen.find("shed ready"), "{screen}");
    let screen = on_a_tty(&["serve"], "1", "shed ready");
    assert!(screen.trim_start().starts_with("shed ready"), "{screen}");
}
