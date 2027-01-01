use std::os::unix::fs::PermissionsExt as _;
use std::path::Path;
use std::process::{Output, Stdio};

use serde_json::{Value, json};

use super::{box_ssh, linked, shed_on};
use crate::common::{self, temp_dir};
use crate::spawn::Program;

fn fed(root: &Path, args: &[&str], input: &[u8]) -> Output {
    shed_on(root, args)
        .typed(input)
        .output()
        .expect("shed runs")
}

fn gone(pid_file: &Path) {
    let pid = std::fs::read_to_string(pid_file).expect("the child's pid");
    common::eventually("the background child to end", || {
        let alive = Program::new("kill")
            .args(["-0", pid.trim()])
            .stderr(Stdio::null())
            .status();
        !alive.expect("kill runs").success()
    });
}

#[test]
fn bug_405_a_heartbeat_is_not_held_behind_a_large_exec_reply() {
    use shed_host::proto::{EventsParams, ExecParams, ExecResult, Method};
    use std::io::BufRead as _;
    use std::time::Duration;

    let seed: toml::Table = toml::from_str(include_str!(
        "../../../../shed-server/tests/seeds/bug-405.toml"
    ))
    .expect("seed");
    let number = |key: &str| {
        let n = seed[key].as_integer().and_then(|n| u64::try_from(n).ok());
        n.expect("a number")
    };
    let bytes = number("reply_bytes");
    let root = temp_dir("exec-beat");
    let dir = root.join("remote");
    let server = common::Server::start(&dir);
    let hands = server.1.clone();
    let socket = shed_host::Paths::in_dir(&dir).socket;
    let mut events = shed_client::Conn::connect(&socket).expect("connect");
    let _: Value = events
        .call(Method::Heartbeat, &json!({}))
        .expect("heartbeat");
    let _: Value = events
        .call(Method::Events, &EventsParams::default())
        .expect("events");
    let start = hands.now();
    let beat = Duration::from_secs(number("beat_secs"));
    let (reader, _writer) = events.split();
    reader
        .get_ref()
        .set_read_timeout(Some(beat * 3))
        .expect("timeout");
    let clock = hands.clone();
    let first = std::thread::spawn(move || {
        let line = reader.lines().next().expect("a line").expect("a beat");
        (line, clock.now() - start)
    });
    common::eventually("the server's wait for the beat", || {
        let slack = Duration::from_secs(1);
        let beats = start + beat.saturating_sub(slack)..start + beat + slack;
        hands.waits().iter().any(|at| beats.contains(at))
    });
    let nearly = beat.saturating_sub(Duration::from_millis(500));
    while let Some(left) = nearly.checked_sub(hands.now() - start) {
        hands.advance(left.clamp(Duration::from_millis(1), Duration::from_secs(1)));
    }
    let exec = std::thread::spawn(move || {
        let mut calls = shed_client::Conn::connect(&socket).expect("connect");
        let params = ExecParams {
            cmd: ["head", "-c", &bytes.to_string(), "/dev/zero"]
                .map(str::to_owned)
                .into(),
            ..ExecParams::default()
        };
        let ran: ExecResult = calls.call(Method::Exec, &params).expect("exec");
        ran.stdout.len()
    });
    let (line, late) = first.join().expect("a first line");
    assert!(line.contains("\"heartbeat\""), "{line}");
    assert_eq!(
        u64::try_from(exec.join().expect("exec ends")).ok(),
        Some(bytes)
    );
    assert!(
        late < beat + Duration::from_millis(number("late_ms")),
        "the beat came {late:?} after the stream started, held behind the reply"
    );
}

fn exec_and_files(root: &Path, on: &[&str]) {
    let dir = root.join("remote");
    let shed = |args: &[&str], input: &[u8]| fed(root, &[on, args].concat(), input);
    let refused = |out: &Output, why: &str| {
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert!(!out.status.success() && out.stdout.is_empty(), "{out:?}");
        assert!(stderr.contains("IO: ") && stderr.contains(why), "{stderr}");
    };
    let script = r"printf 'a\377\0b'; printf 'e\376' >&2; exit 7";
    let out = shed(&["exec", "--", "sh", "-c", script], b"");
    assert_eq!(out.stdout, b"a\xff\0b");
    assert_eq!(out.stderr, b"e\xfe");
    assert_eq!(out.status.code(), Some(7));
    assert_eq!(
        shed(&["exec", "-i", "--", "cat"], b"in\xff\0").stdout,
        b"in\xff\0"
    );

    let returned = dir.join(format!("returned{}", on.len()));
    let script = format!("sleep 600 & echo $! > '{}'", returned.display());
    let started = shed_host::clock::now();
    assert!(
        shed(&["exec", "--", "sh", "-c", &script], b"")
            .status
            .success()
    );
    assert!(started.elapsed() < shed_host::clock::PATIENCE);
    gone(&returned);
    let timed_out = dir.join(format!("timed-out{}", on.len()));
    let script = format!("sleep 600 & echo $! > '{}'; wait", timed_out.display());
    for secs in ["0.5", "5", "50"] {
        let run = ["exec", "--timeout", secs, "--", "sh", "-c", &script];
        refused(&shed(&run, b""), "timed out");
        if std::fs::read_to_string(&timed_out).is_ok_and(|pid| !pid.is_empty()) {
            break;
        }
    }
    gone(&timed_out);

    let file = dir.join(format!("blob{}", on.len()));
    let path = file.to_str().expect("utf-8 path");
    std::fs::write(&file, b"old").expect("write");
    std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o640)).expect("chmod");
    let bytes: Vec<u8> = (0..=255).chain((0..=255).rev()).collect();
    assert!(shed(&["file", "write", path], &bytes).status.success());
    let mode = std::fs::metadata(&file)
        .expect("written")
        .permissions()
        .mode();
    assert_eq!(
        (std::fs::read(&file).expect("read"), mode & 0o777),
        (bytes.clone(), 0o640)
    );
    assert_eq!(shed(&["file", "read", path], b"").stdout, bytes);
    outline_and_lines(&dir, &shed);

    let big = dir.join(format!("big{}", on.len()));
    let file = std::fs::File::create(&big).expect("create");
    file.set_len((8 << 20) + 1).expect("grow");
    let path = big.to_str().expect("utf-8 path");
    refused(&shed(&["file", "read", path], b""), "over the reply limit");
    let flood = ["exec", "--", "head", "-c", "8388609", "/dev/zero"];
    refused(&shed(&flood, b""), "over the reply limit");
    let most = ["exec", "--", "head", "-c", "8388608", "/dev/zero"];
    assert_eq!(shed(&most, b"").stdout.len(), 8 << 20);
}

fn outline_and_lines(dir: &Path, shed: &dyn Fn(&[&str], &[u8]) -> Output) {
    let file = dir.join("job.rs");
    let path = file.to_str().expect("utf-8 path");
    let source = "struct Job {\n    id: u64,\n}\n\nimpl Job {\n    fn run(&self) {}\n}\n";
    std::fs::write(&file, source).expect("write");
    let text = shed(&["code", "outline", path], b"");
    let want = format!(
        "{path} (rust, 7 lines, 3 symbols)\n  struct Job [1-3]\n  impl Job [5-7]\n    fn run [6-6]\n"
    );
    assert_eq!(String::from_utf8_lossy(&text.stdout), want, "{text:?}");
    let json = shed(&["--json", "code", "outline", path], b"").stdout;
    let json: Value = serde_json::from_slice(&json).expect("json");
    assert_eq!(
        json["symbols"][2],
        json!({"kind": "fn", "name": "run", "start": 6, "end": 6, "depth": 1})
    );
    assert_eq!(
        (json["lang"].as_str(), json["lines"].as_u64()),
        (Some("rust"), Some(7))
    );
    let span = shed(&["file", "read", path, "--lines", "2-3"], b"").stdout;
    assert_eq!(span, b"    id: u64,\n}\n");
    assert_eq!(
        shed(&["file", "read", path, "--lines", "7"], b"").stdout,
        b"}\n"
    );
    assert!(
        shed(&["file", "read", path, "--lines", "8-9"], b"")
            .stdout
            .is_empty()
    );
    let dir_path = dir.to_str().expect("utf-8 path");
    let found = shed(
        &["code", "grep", "-F", "fn run", "-g", "*.rs", dir_path],
        b"",
    );
    let want = "job.rs\n  impl Job > fn run [6-6]\n    6:     fn run(&self) {}\n1 match in 1 file, 1 file searched\n";
    assert_eq!(String::from_utf8_lossy(&found.stdout), want, "{found:?}");
    let json = shed(&["--json", "code", "grep", "-w", "id", dir_path], b"").stdout;
    let json: Value = serde_json::from_slice(&json).expect("json");
    assert_eq!(
        json["files"][0]["groups"][0],
        json!({"scope": [{"kind": "struct", "name": "Job", "start": 1, "end": 3, "depth": 0}],
               "lines": [{"n": 2, "text": "    id: u64,"}]})
    );
    let ranked = shed(&["code", "find", "-g", "*.rs", "job run", dir_path], b"");
    let want = "1. job.rs (rust, 7 lines)\n     why: name is job; lines: job 2, run 1\n     struct Job [1-3]\n     impl Job [5-7]\n     fn run [6-6]\n1 of 1 file, 1 searched\n";
    assert_eq!(String::from_utf8_lossy(&ranked.stdout), want, "{ranked:?}");
    let json = shed(
        &["--json", "code", "find", "--top", "1", "id", dir_path],
        b"",
    )
    .stdout;
    let json: Value = serde_json::from_slice(&json).expect("json");
    assert_eq!(
        (&json["files"][0]["path"], &json["files"][0]["why"]),
        (&json!("job.rs"), &json!(["lines: id 1"]))
    );
    let bad = shed(&["code", "grep", "a(?=b)", dir_path], b"");
    let stderr = String::from_utf8_lossy(&bad.stderr);
    assert!(
        !bad.status.success() && stderr.contains("INVALID_PARAMS"),
        "{stderr}"
    );
    let missing = shed(&["code", "outline", &format!("{path}.gone")], b"");
    let stderr = String::from_utf8_lossy(&missing.stderr);
    assert!(
        !missing.status.success() && stderr.contains("IO: ") && stderr.contains(".gone"),
        "{stderr}"
    );
}

#[test]
fn exec_and_file_return_exact_bytes_and_codes_here_and_over_the_held_link() {
    let root = temp_dir("exec");
    let (_remote, _local) = linked(&root);
    exec_and_files(&root, &[]);
    let ssh = box_ssh(&root);
    exec_and_files(&root, &["--on", "box"]);
    assert_eq!(box_ssh(&root), ssh, "no ssh per call while the link is up");
}
