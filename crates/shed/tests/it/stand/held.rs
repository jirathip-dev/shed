use std::collections::BTreeMap;
use std::ffi::OsString;
use std::os::unix::process::ExitStatusExt as _;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use serde_json::{Value, json};
use shed_core::screen::Size;
use shed_core::terminal::Terminal;
use shed_host::clock;
use shed_host::host::{self, Host};
use shed_host::runner::sync::{run_timeout, talk_timeout};

use crate::common::{eventually, path_from, temp_dir};
use crate::ctl;

fn both<T>(name: &str, calls: impl Fn(&Path) -> T) -> [T; 2] {
    ["real", "stood-in"].map(|which| {
        let dir = temp_dir(&format!("held-{name}-{which}"));
        ctl::fake(&dir.join("ctl"), ctl::SERVES);
        let mut vars = BTreeMap::from([
            ("PATH".into(), path_from(&[])),
            ("SHED".into(), OsString::from("s-1")),
        ]);
        if name == "ctl" {
            vars.insert(ctl::TOOLS.into(), dir.join("ctl").into());
        }
        let host = Host::new(vars, (PathBuf::from("/shed"), dir.clone()), None);
        host::within(Some(Arc::clone(&host)), || {
            if which == "stood-in" {
                super::stand_in_all(&host);
            }
            calls(&dir)
        })
    })
}

const MINUTE: Duration = Duration::from_mins(1);

fn gives(cmd: &[&str], vars: &[(&str, &str)], typed: &str) -> (Option<i32>, String, String) {
    let at = host::cwd().expect("a folder");
    let ran = talk_timeout(cmd[0], &cmd[1..], Some(&at), vars, MINUTE, |input, _| {
        input.write_all(typed.as_bytes()).ok();
    });
    let ((), out) = ran.expect("it runs");
    let text = |bytes: &[u8]| String::from_utf8_lossy(bytes).into_owned();
    (out.status.code(), text(&out.stdout), text(&out.stderr))
}

#[test]
fn a_service_manager_logs_answers_and_refuses_as_the_real_script_does() {
    let calls: [&[&str]; 4] = [
        &["print", "gui/501/dev.shed.serve"],
        &["bootstrap", "gui/501", "a b.plist"],
        &["--user", "show", "-p", "ActiveState", "dev.shed.serve"],
        &["bootout"],
    ];
    let states = [
        &[][..],
        &[("CTL_STATE", "inactive")],
        &[("CTL_STATE", "failed"), ("CTL_PROGRAM", "/x y/shed")],
    ];
    let [real, stood_in] = both("ctl", |dir| {
        let ctl = ["launchctl", "systemctl"].map(|c| dir.join("ctl").join(c));
        let mut all = Vec::new();
        for (ctl, args) in ctl.iter().zip([&calls[..2], &calls[2..]]) {
            for (args, vars) in args.iter().flat_map(|a| states.map(|s| (a, s))) {
                let cmd = [&[ctl.to_str().expect("utf-8")][..], args].concat();
                all.push(gives(&cmd, vars, ""));
            }
        }
        (all, ctl::log(&dir.join("ctl")))
    });
    assert_eq!(real, stood_in);
    let [real, stood_in] = both("no-ctl", |_| {
        ["launchctl", "systemctl"].map(|c| gives(&[c, "print", "x"], &[], ""))
    });
    assert_eq!(real, stood_in);
}

#[test]
fn a_scripted_agent_answers_line_for_line_as_its_script_does() {
    let tests = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests");
    let file = |name: &str| tests.join(name).to_str().expect("utf-8").to_owned();
    let (replay, stream) = (file("replay.py"), file("fake_stream.py"));
    let lines = |text: &str| -> Vec<Value> {
        let lines = text.lines().map(serde_json::from_str);
        lines.map(|l| l.expect("JSON")).collect()
    };
    let recordings = ["acp-claude-tools", "acp-codex-error", "stream-claude-plain"];
    let [real, stood_in] = both("agents", |dir| {
        let replays = recordings.map(|name| {
            let recorded = file(&format!("fixtures/recorded/{name}.jsonl"));
            let text = std::fs::read_to_string(&recorded).expect("a recording");
            let sent = lines(&text).into_iter();
            let sent = sent.filter_map(|mut l| Some(l.get_mut("in")?.take()));
            let sent: Vec<String> = sent.map(|l| l.to_string()).collect();
            let mut typed = sent.join("\n") + "\n";
            typed.push_str("{\"id\": 900, \"method\": \"no/such\"}\n");
            let (code, out, _) = gives(&["python3", &replay, &recorded], &[], &typed);
            (code, lines(&out))
        });
        let [log, store] = ["log", "store"].map(|f| dir.join(f).display().to_string());
        std::fs::create_dir(&store).expect("the store");
        std::fs::write(dir.join("mcp"), "[1]\n").expect("the servers");
        let base = ["python3", &stream, "--log", &log, "--store", &store];
        let typed = ["hi", "tool", "mcp", "by m-1", "env SHED", "env NONE"];
        let typed = typed.map(|p| format!("{}\n", json!({"prompt": p})));
        let mcp = dir.join("mcp").display().to_string();
        let starts: [&[&str]; 4] = [
            &["--session-id", "a", "--model", "m", "--mcp-config", &mcp],
            &["--session-id", "a"],
            &["--resume", "a"],
            &["--resume", "b"],
        ];
        let streams = starts.map(|args| {
            let (code, out, err) = gives(&[&base[..], args].concat(), &[], &typed.concat());
            (code, lines(&out), err)
        });
        let kept = std::fs::read_to_string(&log).expect("the starts");
        (replays, streams, lines(&kept).len())
    });
    assert_eq!(real, stood_in);
}

#[test]
fn the_machine_s_numbers_have_the_real_ones_shape() {
    let has = |n: u64| n > 0;
    let [real, stood_in] = both("stats", |dir| {
        let s = shed_host::stats::system(dir);
        assert!(s.load_per_cpu >= 0.0 && s.mem_pressure_pct <= 100, "{s:?}");
        assert!(s.mem_free_mb <= s.mem_total_mb && s.disk_free_mb <= s.disk_total_mb);
        let all = [s.at, s.uptime_s, s.cpus, s.mem_total_mb, s.disk_total_mb];
        (all.map(has), s.mem_level.is_some())
    });
    assert_eq!(real, stood_in);
    assert_eq!(real.0, [true; 5]);
}

#[test]
fn a_program_without_a_terminal_gives_what_the_real_one_does() {
    let calls: &[&[&str]] = &[
        &["true"],
        &["false"],
        &["seq", "3"],
        &["seq", "2.5"],
        &["seq", "0"],
        &["echo", "a", "b"],
        &["cat"],
        &["sleep", "0"],
        &[
            "sh",
            "-c",
            "printf 'a\\tb\\033[1m%s\\n' \"$SHED\" one; exit 3",
        ],
        &["sh", "-c", "echo \"in=$SHED:$NONE\"; false"],
        &["sh", "-c", "echo one > f; echo two >> f; touch g; exec cat"],
        &["sh", "-c", "read a; read b; echo \"$a-$b\"; read c"],
        &["sh", "-c", "while read l; do echo \"got:$l\"; done; seq 2"],
        &["sh", "-c", "echo hello 2>/dev/null"],
        &["sh", "-c", "echo a > g > f; printf '\\a\\\\'; exit 2.5"],
    ];
    let [real, stood_in] = both("programs", |dir| {
        let runs = calls.iter().map(|cmd| {
            let ran = gives(cmd, &[], "first\nsecond\n");
            let file = std::fs::read_to_string(dir.join("f")).ok();
            let made = dir.join("g").exists();
            (cmd, ran, file, made)
        });
        runs.collect::<Vec<_>>()
    });
    assert_eq!(real, stood_in);
}

#[test]
fn a_stand_in_past_its_limit_ends_in_a_loop_and_with_its_output_closed() {
    const QUIET: &str = "exec >/dev/null 2>&1; sleep 100";
    const CALLS: [&[&str]; 2] = [
        &["sh", "-c", "while true; do :; done"],
        &[super::cloud::PROVIDER, "exec", "vm", "--", QUIET],
    ];
    let dir = temp_dir("held-limit");
    let root = dir.to_str().expect("utf-8").to_owned();
    let vm = json!({"vms": {"vm": {"home": root, "programs": root}}});
    std::fs::write(dir.join("state.json"), vm.to_string()).expect("the machine");
    for cmd in CALLS {
        let (told, ended) = std::sync::mpsc::channel();
        let root = root.clone();
        std::thread::spawn(move || {
            let (vars, limit) = ([("FAKE_CLOUD_ROOT", &*root)], Duration::from_millis(100));
            let ran = super::within(|| run_timeout(cmd[0], &cmd[1..], None, &vars, limit));
            told.send(ran.map_err(|e| e.kind())).ok();
        });
        let ran = ended.recv_timeout(MINUTE / 4).expect("it ends");
        assert_eq!(ran.unwrap_err(), std::io::ErrorKind::TimedOut, "{cmd:?}");
    }
}

type Talk<'a> = (&'a str, &'a [(&'a str, &'a str)], &'a str);

#[test]
fn a_shell_in_a_terminal_shows_and_ends_as_the_real_one_does() {
    let talks: &[Talk<'_>] = &[
        ("stty size; exec sleep 100", &[], "24 80"),
        (
            "echo ready; read x; echo \"[$x]\"; exit 4",
            &[("ready", "yes\r")],
            "[yes]",
        ),
        (
            "stty -echo; printf ready; read a; printf '\\nb %s' \"$a\"; read b",
            &[("ready", "k\r"), ("b k", "\r")],
            "b k",
        ),
        (
            "echo go; exec cat",
            &[("go", "typed\r"), ("typed\ntyped", "\u{4}")],
            "typed",
        ),
        (
            "echo go; exec cat > got; true",
            &[("go", "typed\r"), ("typed", "\u{4}")],
            "typed",
        ),
        (
            "while read l; do echo \"old:$l\"; done",
            &[("", "a\r"), ("old:a", "\u{4}")],
            "old:a",
        ),
        (
            "printf '\\033[?1049h\\033[H\\033[2Jtop'; read x",
            &[],
            "top",
        ),
        ("sleep 0.1; echo late; sleep 100; true", &[], "late"),
    ];
    let [real, stood_in] = both("terminal", |dir| {
        let runs = talks.iter().map(|(script, typed, last)| {
            let size = Size { rows: 24, cols: 80 };
            let none: [(&str, &str); 0] = [];
            let ran = Terminal::spawn(&["sh", "-c", script], dir, none, size).expect("it starts");
            let shows = |what: &str| {
                let shown = clock::poll(clock::PATIENCE, || ran.screen().contains(what));
                let ended = ran.try_wait();
                assert!(shown, "{script}: {:?} {ended:?}", ran.screen());
            };
            for (after, keys) in *typed {
                shows(after);
                ran.write(keys.as_bytes()).expect("typed");
            }
            shows(last);
            let stays = script.contains("100") || script.ends_with("read x");
            if stays {
                ran.kill(Duration::from_secs(1)).expect("killed");
            }
            let mut ended = None;
            eventually("its end", || {
                ended = ran.try_wait().expect("asked");
                ended.is_some()
            });
            let mut output = ran.subscribe();
            while output.blocking_recv().is_some() {}
            let text = ran.screen().trim_end().to_owned();
            let got = std::fs::read_to_string(dir.join("got")).ok();
            (*script, text, ended.map(|e| (e.code(), e.signal())), got)
        });
        runs.collect::<Vec<_>>()
    });
    assert_eq!(real, stood_in);
}
