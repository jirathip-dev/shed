use std::path::Path;

use serde_json::{Value, json};
use shed_client::Conn;
use shed_server::Paths;
use shed_server::proto::{Applied, Method, Policy, SetParams, Setting};

use crate::common::{self, Server, temp_dir};
use crate::{fake_agent, first_turn, ok, until};

fn set(dir: &Path, name: &str, to: Setting, confirm: bool) -> Applied {
    let mut conn = Conn::connect(&Paths::in_dir(dir).socket).expect("connect");
    let name = name.to_owned();
    let params = SetParams { name, to, confirm };
    conn.call(Method::Set, &params).expect("acp.set")
}

fn session(dir: &Path, name: &str) -> Value {
    let info: Value = serde_json::from_str(&ok(dir, &["get", name])).expect("JSON");
    info["session"].clone()
}

fn turn(dir: &Path, name: &str, prompt: &str) -> String {
    ok(dir, &["send", name, prompt]);
    until(dir, name, "done");
    ok(dir, &["read", name, "--lines", "1"])
}

fn effort(to: &str) -> Setting {
    Setting {
        effort: Some(to.to_owned()),
        policy: None,
    }
}

fn started(dir: &Path, name: &str, run: &[&str], agent: &[&str]) {
    let agent_path = fake_agent();
    let fake = ["--", "python3", agent_path.to_str().expect("utf-8")];
    let head = ["run", "--name", name, "--acp", "fake"];
    ok(dir, &[&head[..], run, &fake, agent].concat());
    let ready = ["wait", name, "--output", "ACP session ready"];
    ok(dir, &[&ready[..], &["--timeout", "10"]].concat());
}

#[test]
fn effort_and_policy_change_live_when_the_agent_and_driver_can() {
    let dir = temp_dir("acp-set-live");
    let _server = Server::start(&dir);
    started(&dir, "l", &[], &["--effort-option"]);
    common::eventually("the session", || {
        let s = session(&dir, "l");
        (
            &s["effort"],
            &s["effort_live"],
            &s["policy"],
            &s["policy_live"],
        ) == (&json!("low"), &json!(true), &json!("ask"), &json!(true))
    });
    assert_eq!(set(&dir, "l", effort("high"), false), Applied::Live);
    common::eventually("the agent's effort", || {
        session(&dir, "l")["effort"] == "high"
    });
    let allow = Setting {
        effort: None,
        policy: Some(Policy::Allow),
    };
    assert_eq!(set(&dir, "l", allow, false), Applied::Live);
    common::eventually("the policy", || session(&dir, "l")["policy"] == "allow");
    assert_eq!(turn(&dir, "l", "tool"), "wrote notes.txt\n");
}

#[test]
fn an_effort_on_the_command_line_says_a_restart_is_needed_then_restarts_on_the_same_session() {
    let dir = temp_dir("acp-set-restart");
    let _server = Server::start(&dir);
    let providers = Paths::in_dir(&dir).providers();
    std::fs::create_dir_all(&providers).expect("providers dir");
    let record = "id = \"fake\"\neffort_args = [\"--effort\", \"{effort}\"]\n\
                  efforts = [\"low\", \"high\"]\n";
    std::fs::write(providers.join("fake.toml"), record).expect("write the record");
    let history = dir.join("r.jsonl");
    let history = history.to_str().expect("utf-8");
    let agent = ["--history", history, "--unique"];
    started(&dir, "r", &["--effort", "high"], &agent);
    first_turn(&dir, "r");
    let before = session(&dir, "r");
    assert_eq!(
        (&before["effort"], &before.get("effort_live")),
        (&json!("high"), &None)
    );
    assert_eq!(set(&dir, "r", effort("low"), false), Applied::RestartNeeded);
    assert_eq!(session(&dir, "r")["effort"], "high", "nothing changed");
    assert!(turn(&dir, "r", "args").ends_with(" --effort high\n"));
    assert_eq!(set(&dir, "r", effort("low"), true), Applied::Restarted);
    common::eventually("the new effort", || session(&dir, "r")["effort"] == "low");
    assert!(turn(&dir, "r", "args").ends_with(" --effort low\n"));
    assert_eq!(session(&dir, "r")["id"], before["id"]);
    let read = ok(&dir, &["read", "r"]);
    assert!(read.starts_with("> hi\nyou said: hi\n> args\n"), "{read}");
}
