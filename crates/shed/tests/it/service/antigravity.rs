use std::path::Path;
use std::process::Command;

use serde_json::{Value, json};

use super::{shed, text, unaged};
use crate::common::{Server, temp_dir};

const P: &str = "antigravity-acp";
const LINK: &str = "https://accounts.google.com/o/oauth2/v2/auth?redirect_uri=http%3A%2F%2F127.0.0.1%3A57865%2Fauth%2Faicode&access_type=offline&scope=https%3A%2F%2Fwww.googleapis.com%2Fauth%2Fcloud-platform%20https%3A%2F%2Fwww.googleapis.com%2Fauth%2Fuserinfo.email%20https%3A%2F%2Fwww.googleapis.com%2Fauth%2Fuserinfo.profile&code_challenge=Xk3vQ9mB2rT7wLpZ8nY4cF6hJ1sD5gA0eU2iO3kP7qW&code_challenge_method=S256&state=9f2c4e7a1b3d5f6e8a0c2b4d6f8e1a3c&response_type=code&client_id=123456789012-a1b2c3d4e5f6g7h8i9j0k1l2m3n4o5p6.apps.googleusercontent.com";

fn run(home: &Path, args: &[&str]) -> String {
    let d = home.to_str().expect("utf-8");
    let out = shed(home, &[&["--dir", d], args].concat());
    assert!(out.status.success(), "{args:?}: {out:?}");
    text(&out)
}

fn agents(home: &Path, args: &[&str]) {
    let fake = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/fake_agy.py");
    let cmd = [&["python3", fake.to_str().expect("utf-8")], args].concat();
    let agents =
        json!({"agents": [{"id": P, "version": "1.5.2", "distribution": "binary", "cmd": cmd}]});
    std::fs::write(home.join("agents.json"), agents.to_string()).expect("agents.json");
}

fn assert_server_stopped(home: &Path, login: &str) {
    let folder = home.join("accounts/antigravity-acp/work");
    let pid = std::fs::read_to_string(folder.join("agy.pid")).expect("agy.pid");
    let alive = Command::new("kill")
        .args(["-0", &pid])
        .output()
        .expect("kill -0");
    assert!(
        !alive.status.success(),
        "ACP server {pid} still runs: {login}"
    );
    assert!(
        !folder.join("lingered").exists(),
        "login waited out the ACP server: {login}"
    );
    assert_eq!(status(home)["login"], Value::Null, "{login}");
}

fn status(home: &Path) -> Value {
    let out = run(home, &["--json", "account", "status", P, "work"]);
    serde_json::from_str(&out).expect("JSON")
}

#[test]
fn antigravity_signs_in_over_acp_into_the_account_s_folder_and_doctor_names_the_login() {
    let home = temp_dir("antigravity");
    let h = home.to_str().expect("utf-8");
    let _server = Server::with_env(&home, "3600", &[("HOME", h)]);
    run(&home, &["account", "add", P, "work"]);
    let token = home.join("accounts/antigravity-acp/work/antigravity-acp/acp_token.json");

    assert_eq!(status(&home)["flow"]["state"], "signed_out");
    let doctor = text(&shed(&home, &["--dir", h, "doctor"]));
    let row = format!("FAIL  account  {P}/work signed out; fix: shed account login {P} work\n");
    assert!(doctor.contains(&row), "{doctor}");

    let missing = shed(&home, &["--dir", h, "account", "login", P, "work"]);
    assert!(!missing.status.success(), "{missing:?}");
    let missing = text(&missing);
    assert!(
        missing.contains("fix: shed agents add antigravity-acp"),
        "{missing}"
    );

    agents(&home, &[]);
    let login = run(&home, &["account", "login", P, "work"]);
    assert!(
        login
            .replace('\n', "")
            .contains(&format!("authenticate the ACP server: {LINK}"))
            && login.contains("signed in with Google"),
        "{login}"
    );
    assert!(token.is_file(), "{login}");
    assert_server_stopped(&home, &login);
    let ready = status(&home);
    assert_eq!(
        (&ready["flow"]["state"], &ready["line"]),
        (
            &json!("signed_in"),
            &json!("signed in with Google · usage: not exposed (no project in acp_token.json)")
        ),
        "{ready}"
    );
    let ls = run(&home, &["account", "ls"]);
    assert!(ls.contains("antigravity-acp/work  signed_in  "), "{ls}");

    std::fs::remove_file(&token).expect("rm token");
    assert_eq!(status(&home)["flow"]["state"], "signed_out");
}

#[test]
fn a_failed_antigravity_sign_in_exits_non_zero_with_the_error_and_stops_the_acp_server() {
    let home = temp_dir("antigravity-fail");
    let h = home.to_str().expect("utf-8");
    let _server = Server::with_env(&home, "3600", &[("HOME", h)]);
    run(&home, &["account", "add", P, "work"]);
    agents(&home, &["fail"]);
    let out = shed(&home, &["--dir", h, "account", "login", P, "work"]);
    let login = text(&out);
    assert!(!out.status.success(), "{login}");
    assert!(login.contains("sign-in failed: "), "{login}");
    assert_server_stopped(&home, &login);
    assert_eq!(status(&home)["flow"]["state"], "signed_out");
}

const CURL: &str = "#!/bin/sh\n\
echo \"$*\" >> \"$GEMINI_HOME/curl-args\"\n\
cat >> \"$GEMINI_HOME/curl-stdin\"\n\
case \"$*\" in\n\
  *oauth2.example*) echo '{\"access_token\": \"ya29.fake\", \"expires_in\": 3599}' ;;\n\
  *v1internal:retrieveUserQuotaSummary*)\n\
    case \"$*\" in\n\
      *'User-Agent: antigravity/acp/'*) cat \"$GEMINI_HOME/quota-summary.json\" ;;\n\
      *) echo '{\"error\": {\"code\": 403, \"message\": \"The caller does not have permission\", \"status\": \"PERMISSION_DENIED\"}}' ;;\n\
    esac ;;\n\
esac\n";

const TOKEN: &str = r#"{"client_id": "cid.apps.googleusercontent.com", "client_secret": "GOCSPX-fake",
"refresh_token": "1//0gFAKErefresh", "token_uri": "https://oauth2.example/token",
"scopes": ["https://www.googleapis.com/auth/cloud-platform"], "project_id": "fake-project-1"}"#;

fn signed_in(home: &Path, name: &str, token: &str, summary: Option<&str>) -> std::path::PathBuf {
    run(home, &["account", "add", P, name]);
    let folder = home.join(format!("accounts/antigravity-acp/{name}"));
    std::fs::create_dir_all(folder.join(P)).expect("token folder");
    std::fs::write(folder.join(P).join("acp_token.json"), token).expect("token");
    if let Some(summary) = summary {
        std::fs::write(folder.join("quota-summary.json"), summary).expect("answer");
    }
    folder
}

fn with_fake_curl(name: &str) -> (std::path::PathBuf, Server) {
    use std::os::unix::fs::PermissionsExt as _;
    let home = temp_dir(name);
    let bin = home.join("curl-bin");
    std::fs::create_dir_all(&bin).expect("bin");
    std::fs::write(bin.join("curl"), CURL).expect("fake curl");
    std::fs::set_permissions(bin.join("curl"), std::fs::Permissions::from_mode(0o755))
        .expect("chmod");
    let path = crate::common::path_from(&[&bin]);
    let path = path.to_str().expect("utf-8 PATH");
    let h = home.to_str().expect("utf-8");
    let server = Server::with_env(&home, "3600", &[("HOME", h), ("PATH", path)]);
    (home, server)
}

fn read(home: &Path, name: &str) -> Value {
    let out = run(home, &["--json", "account", "status", P, name]);
    let status: Value = serde_json::from_str(&out).expect("JSON");
    json!([status["usage"]["windows"], status["line"]])
}

#[test]
fn antigravity_reads_both_5h_and_7d_quota_windows_from_cloud_code_and_auto_ranks_by_tightest() {
    let (home, _server) = with_fake_curl("antigravity-usage");
    let fixture =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/antigravity-quota-summary.json");
    let recorded = std::fs::read_to_string(fixture).expect("fixture");

    let work = signed_in(&home, "work", TOKEN, Some(&recorded));
    let line = "signed in with Google";
    let windows = |u5: u32, r5: u64, u7: u32, r7: u64| {
        json!([
            {"id": "5h", "used_pct": u5, "resets_at": r5},
            {"id": "7d", "used_pct": u7, "resets_at": r7}
        ])
    };
    assert_eq!(
        read(&home, "work"),
        json!([windows(75, 4_100_605_200, 40, 4_101_116_400), line])
    );
    let args = std::fs::read_to_string(work.join("curl-args")).expect("curl ran");
    let stdin = std::fs::read_to_string(work.join("curl-stdin")).expect("curl read");
    assert!(
        !args.contains("1//0gFAKErefresh")
            && !args.contains("ya29.fake")
            && !args.contains("GOCSPX-fake"),
        "{args}"
    );
    assert!(
        stdin.contains("refresh_token=1//0gFAKErefresh")
            && stdin.contains("Authorization: Bearer ya29.fake")
            && args.contains("User-Agent: antigravity/acp/")
            && args.contains("v1internal:retrieveUserQuotaSummary")
            && args.contains(r#"{"project":"fake-project-1"}"#),
        "{stdin}{args}"
    );

    let roomy = recorded.replace("0.25", "0.9");
    signed_in(&home, "spare", TOKEN, Some(&roomy));
    assert_eq!(
        read(&home, "spare"),
        json!([windows(10, 4_100_605_200, 40, 4_101_116_400), line])
    );
    let full = recorded.replace("\"remainingFraction\": 0.25,", "");
    signed_in(&home, "full", TOKEN, Some(&full));
    assert_eq!(
        read(&home, "full"),
        json!([windows(100, 4_100_605_200, 40, 4_101_116_400), line])
    );
    let ls = unaged(&run(&home, &["account", "ls", P]));
    let rows: Vec<_> = ls.lines().skip(1).collect();
    assert_eq!(
        rows,
        [
            format!("{P}/default  signed_out  -  -  -  -  "),
            format!("{P}/spare  signed_in  ago  -  5h 10%,7d 40%  -  {line}"),
            format!("{P}/work  signed_in  ago  -  5h 75%,7d 40%  -  {line}"),
            format!("{P}/full  signed_in  ago  -  5h 100%,7d 40%  -  {line}"),
        ],
        "{ls}"
    );
}

#[test]
fn an_antigravity_account_without_readable_usage_shows_none_and_says_why() {
    let (home, _server) = with_fake_curl("antigravity-no-usage");
    let no_project = TOKEN.replace(r#", "project_id": "fake-project-1""#, "");
    signed_in(&home, "bare", &no_project, None);
    let denied = r#"{"error": {"code": 403, "message": "denied", "status": "PERMISSION_DENIED"}}"#;
    signed_in(&home, "denied", TOKEN, Some(denied));
    let line = "signed in with Google · usage:";
    assert_eq!(
        read(&home, "bare"),
        json!([
            null,
            format!("{line} not exposed (no project in acp_token.json)")
        ])
    );
    assert_eq!(
        read(&home, "denied"),
        json!([null, format!("{line} not read (PERMISSION_DENIED)")])
    );
    let ls = unaged(&run(&home, &["account", "ls", P]));
    assert!(
        ls.contains(&format!(
            "{P}/bare  signed_in  ago  -  -  -  {line} not exposed (no project in acp_token.json)\n"
        )),
        "{ls}"
    );
}

#[test]
fn antigravity_acp_session_records_daily_account_usage_rollup_with_unknown_cost() {
    let home = temp_dir("antigravity-rollup");
    let h = home.to_str().expect("utf-8");
    let _server = Server::with_env(&home, "3600", &[("HOME", h)]);
    agents(&home, &[]);
    signed_in(&home, "work", TOKEN, None);
    run(
        &home,
        &["run", "--acp", P, "--account", "work", "--name", "lane"],
    );
    let socket = shed_host::Paths::in_dir(&home).socket;
    crate::common::eventually("acp ready", || {
        let mut c = shed_client::Conn::connect(&socket).expect("connect");
        let info: shed_host::proto::TerminalInfo = c
            .call(shed_host::proto::Method::Get, &json!({"name": "lane"}))
            .expect("get");
        info.session.is_some()
    });
    run(&home, &["send", "lane", "hi\n"]);
    let mut rows: Vec<Value> = Vec::new();
    crate::common::eventually("account.usage rollup", || {
        let mut c = shed_client::Conn::connect(&socket).expect("connect");
        rows = c
            .call(
                shed_host::proto::Method::AccountUsage,
                &json!({"from": "2000-01-01", "to": "2099-12-31", "agent": P}),
            )
            .expect("account.usage");
        !rows.is_empty()
    });
    assert_eq!(rows.len(), 1, "{rows:?}");
    let row = rows.first().expect("row");
    assert_eq!(
        (
            &row["provider"],
            &row["account"],
            &row["agent"],
            &row["tokens"],
            &row["cost"]
        ),
        (
            &json!(P),
            &json!("work"),
            &json!(P),
            &json!({"input": 1200, "cache_read": 48000, "cache_write": 0, "output": 800}),
            &json!("unknown")
        ),
        "{row}"
    );
}
