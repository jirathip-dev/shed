use std::io::{BufRead as _, BufReader, Write as _};

use serde_json::json;
use shed_server::proto::{BUILD, LONG_VERSION, PROTOCOL};

use super::install::old_files;
use super::{job_file, shed, shed_with, text};
use crate::common::{Server, temp_dir};

#[test]
fn doctor_reports_a_missing_job_and_server_with_their_fix_lines() {
    let home = temp_dir("doctor");
    let d = home.to_str().expect("utf-8 dir");
    let out = shed(&home, &["--dir", d, "doctor"]);
    assert_eq!(out.status.code(), Some(1), "{out:?}");
    let report = text(&out);
    let file = job_file(&home);
    assert!(
        report.contains(&format!("FAIL  job      {}: ", file.display()))
            && report.contains("; fix: shed install\n"),
        "{report}"
    );
    let socket = home.join("shed.sock");
    assert!(
        report.contains(&format!("FAIL  socket   {}: ", socket.display())),
        "{report}"
    );

    assert!(shed(&home, &["install"]).status.success());
    let _server = Server::start(&home);
    let report = text(&shed(&home, &["--dir", d, "doctor"]));
    assert!(
        report.contains(&format!("ok    job      {}\n", file.display())),
        "{report}"
    );
    assert!(
        report.contains(&format!("ok    socket   {}\n", socket.display())),
        "{report}"
    );
    let update = "ok    update   dev.shed.update: no pass yet; source ";
    assert!(report.contains(update), "{report}");
    let version = format!("ok    version  shed {LONG_VERSION}\n");
    assert!(report.contains(&version), "{report}");
    assert!(!report.contains("provider"), "{report}");

    std::fs::create_dir(home.join("providers")).expect("providers dir");
    let bad = home.join("providers/claude.toml");
    std::fs::write(&bad, "limit = \"not a list\"\n").expect("bad record");
    let out = shed(&home, &["--dir", d, "doctor"]);
    assert_eq!(out.status.code(), Some(1), "{out:?}");
    let report = text(&out);
    let named = format!("FAIL  provider {}: ", bad.display());
    assert!(
        report.contains(&named) && report.contains("; skipped\n"),
        "{report}"
    );
    let agents: serde_json::Value =
        serde_json::from_str(&text(&shed(&home, &["--dir", d, "--json", "agents"]))).expect("JSON");
    let claude = agents
        .as_array()
        .expect("a list")
        .iter()
        .find(|a| a["id"] == "claude-acp");
    assert_eq!(
        claude.expect("claude-acp")["source"],
        "built-in",
        "the built-in record stays"
    );
}

#[test]
fn doctor_fails_when_the_server_runs_another_build() {
    let home = temp_dir("doctor-build");
    let d = home.to_str().expect("utf-8 dir");
    let listener = std::os::unix::net::UnixListener::bind(home.join("shed.sock")).expect("bind");
    let server = std::thread::spawn(move || {
        let (mut stream, _) = listener.accept().expect("accept");
        let mut hello = String::new();
        BufReader::new(&stream)
            .read_line(&mut hello)
            .expect("hello");
        let other = json!({"jsonrpc": "2.0", "id": 1, "result":
            {"product": "shed", "version": "0.0.0", "build": "56de739", "protocol": PROTOCOL}});
        stream
            .write_all(format!("{other}\n").as_bytes())
            .expect("reply");
    });
    let out = shed(&home, &["--dir", d, "doctor"]);
    server.join().expect("fake server");
    assert_eq!(out.status.code(), Some(1), "{out:?}");
    let report = text(&out);
    assert!(
        report.contains(&format!(
            "FAIL  version  binary {BUILD}, server 56de739; fix: shed install\n"
        )),
        "{report}"
    );
}

#[test]
fn doctor_flags_a_server_outside_a_failed_job() {
    let home = temp_dir("outside");
    let d = home.to_str().expect("utf-8 dir");
    assert!(shed(&home, &["install"]).status.success());
    let _server = Server::start(&home);
    let inactive = if cfg!(target_os = "macos") {
        "print"
    } else {
        "show"
    };
    let out = shed_with(&home, &["--dir", d, "doctor"], &[("CTL_FAIL", inactive)]);
    assert_eq!(out.status.code(), Some(1), "{out:?}");
    let line = format!(
        "FAIL  loaded   a server outside dev.shed.serve answers on {}; fix: stop that server, then ",
        home.join("shed.sock").display()
    );
    assert!(text(&out).contains(&line), "{}", text(&out));
}

#[test]
fn doctor_fails_a_leftover_old_named_update_job_until_install_removes_it() {
    let home = temp_dir("doctor-old-update");
    let d = home.to_str().expect("utf-8 dir");
    assert!(shed(&home, &["install"]).status.success());
    let old: Vec<_> = old_files(&home)
        .into_iter()
        .filter(|f| f.to_string_lossy().contains("shed-update"))
        .collect();
    for file in &old {
        std::fs::write(file, "old\n").expect("old job");
    }
    let out = shed(&home, &["--dir", d, "doctor"]);
    assert_eq!(out.status.code(), Some(1), "{out:?}");
    let files: Vec<String> = old.iter().map(|f| f.display().to_string()).collect();
    let line = format!(
        "FAIL  update   {}: an old-named updater; fix: shed install\n",
        files.join(", ")
    );
    assert!(text(&out).contains(&line), "{line} in {}", text(&out));

    assert!(shed(&home, &["install"]).status.success());
    let report = text(&shed(&home, &["--dir", d, "doctor"]));
    let update = "ok    update   dev.shed.update: no pass yet; source ";
    assert!(report.contains(update), "{report}");
}

#[test]
fn the_doctor_method_gives_the_checks_shed_doctor_prints() {
    let home = temp_dir("doctor-rpc");
    let (d, h) = (home.to_str().expect("utf-8 dir"), home.display());
    let config = format!("{h}/.config");
    let fake = shed_with(&home, &["--version"], &[]);
    assert!(fake.status.success(), "{fake:?}");
    let path = format!("{h}/fake-bin:{}", std::env::var("PATH").unwrap_or_default());
    let env = [
        ("HOME", d),
        ("XDG_RUNTIME_DIR", d),
        ("XDG_CONFIG_HOME", config.as_str()),
        ("SHED_BIN", super::SHED),
        ("PATH", path.as_str()),
    ];
    let _server = Server::with_env(&home, "3600", &env);
    let cli = shed_with(&home, &["--dir", d, "--json", "doctor"], &env[2..3]);
    assert_eq!(cli.status.code(), Some(1), "{cli:?}");
    let cli: serde_json::Value = serde_json::from_slice(&cli.stdout).expect("JSON");

    let socket = shed_server::Paths::in_dir(&home).socket;
    let mut client = shed_client::Conn::connect(&socket).expect("connect");
    let rpc: serde_json::Value = client
        .call(shed_server::proto::Method::Doctor, &json!({}))
        .expect("doctor");
    assert_eq!(rpc, cli);
    let status = |check: &str| {
        let list = rpc.as_array().expect("a list").iter();
        list.into_iter()
            .find(|c| c["check"] == check)
            .map(|c| c["status"].clone())
    };
    assert_eq!(status("job"), Some(json!("fail")), "{rpc}");
    assert_eq!(status("socket"), Some(json!("ok")), "{rpc}");
    assert_eq!(status("version"), Some(json!("ok")), "{rpc}");
}
