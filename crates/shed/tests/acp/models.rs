use std::os::unix::fs::PermissionsExt as _;
use std::path::{Path, PathBuf};

use serde_json::{Value, json};
use shed_server::Paths;

use super::{fake_agent, ok};
use crate::common::{self, Server, temp_dir};

fn lab(name: &str, accounts: &[(&str, &str, bool)]) -> (PathBuf, Server) {
    let dir = temp_dir(name);
    let providers = Paths::in_dir(&dir).providers();
    std::fs::create_dir_all(&providers).expect("providers dir");
    for id in ["fake", "fine"] {
        let record = format!(
            "id = \"{id}\"\nagent = \"{id}\"\nconfig_dir_var = \"FAKE_HOME\"\ntoken_var = \"FAKE_TOKEN\"\n"
        );
        std::fs::write(providers.join(format!("{id}.toml")), record).expect("write the record");
    }
    let server = Server::start(&dir);
    for (agent, account, token) in accounts {
        let file = dir.join("work.token");
        std::fs::write(&file, "sk-fake-oat01-0123456789abcdef").expect("write the token");
        std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o600)).expect("chmod");
        let file = file.to_str().expect("utf-8");
        let with = if *token {
            &["--token-file", file][..]
        } else {
            &[]
        };
        ok(
            &dir,
            &[&["account", "add", agent, account][..], with].concat(),
        );
    }
    (dir, server)
}

fn rows(dir: &Path, filter: &[&str]) -> Vec<Value> {
    let out = ok(dir, &[&["models", "ls", "--json"][..], filter].concat());
    serde_json::from_str(&out).expect("JSON")
}

fn kept(row: &Value) -> Value {
    json!([row["agent"], row["account"], row["models"], row["seen"]])
}

#[test]
fn a_lane_s_models_are_listed_by_agent_and_account_with_their_age_and_outlive_a_restart() {
    let (dir, server) = lab("models-lane", &[("fake", "work", true)]);
    let agent = fake_agent();
    let run = ["run", "--name", "m", "--acp", "fake", "--account", "work"];
    ok(
        &dir,
        &[&run[..], &["--", "python3", agent.to_str().expect("utf-8")]].concat(),
    );
    common::eventually("the row", || rows(&dir, &[]).len() == 1);
    let all = rows(&dir, &[]);
    let row = all.first().expect("a row");
    let models = json!([["fast", "Fast"], ["smart", "Smart"]]);
    assert_eq!(
        (&row["agent"], &row["account"]),
        (&json!("fake"), &json!("work"))
    );
    assert_eq!(row["models"], models);
    assert!(
        row["seen"].as_u64().is_some_and(|s| s > 1_700_000_000_000),
        "{row}"
    );
    assert!(row["age_secs"].as_u64().is_some_and(|a| a < 600), "{row}");
    for (filter, n) in [
        (["--agent", "fake"], 1),
        (["--agent", "fine"], 0),
        (["--account", "work"], 1),
        (["--account", "home"], 0),
    ] {
        assert_eq!(rows(&dir, &filter).len(), n, "{filter:?}");
    }
    let text = ok(&dir, &["models", "ls"]);
    let mut lines = text.lines();
    assert_eq!(lines.next(), Some("AGENT  ACCOUNT  AGE  MODELS"));
    let line = lines.next().unwrap_or_default();
    assert!(
        line.starts_with("fake  work  ") && line.ends_with("s  fast,smart"),
        "{text}"
    );
    ok(&dir, &["kill", "m"]);
    let before = kept(row);
    drop(server);
    let _server = Server::start(&dir);
    let after: Vec<_> = rows(&dir, &[]).iter().map(kept).collect();
    assert_eq!(after, [before]);
}

#[test]
fn the_daily_probe_keeps_a_ready_account_s_models_from_a_scratch_folder_without_a_prompt() {
    let accounts = [
        ("fake", "work", true),
        ("fine", "work", true),
        ("fine", "out", false),
    ];
    let (dir, server) = lab("models-probe", &accounts);
    let state = Paths::in_dir(&dir).state;
    let old = json!({"agent": "fake", "account": "work", "models": [["old", "Old"]], "seen": 1000});
    std::fs::write(
        state.with_file_name("models.json"),
        json!([old]).to_string(),
    )
    .expect("seed");
    let (cwd, history) = (dir.join("cwd.txt"), dir.join("history.jsonl"));
    let fine = format!(
        "pwd > '{}'; exec python3 '{}' --history '{}'",
        cwd.display(),
        fake_agent().display(),
        history.display()
    );
    let agents = json!({"agents": [
        {"id": "fake", "version": "1", "distribution": "binary", "cmd": ["false"]},
        {"id": "fine", "version": "1", "distribution": "binary", "cmd": ["sh", "-c", fine]},
    ]});
    let installed = shed_server::agents::file(&state);
    std::fs::write(installed, agents.to_string()).expect("install");
    drop(server);
    let _server = Server::start(&dir);
    common::eventually("the probe's row", || {
        rows(&dir, &["--agent", "fine"]).len() == 1
    });
    let all: Vec<_> = rows(&dir, &[]).iter().map(kept).collect();
    let fine = rows(&dir, &["--agent", "fine"]);
    let seen = fine.first().map(|r| r["seen"].clone()).unwrap_or_default();
    let models = json!([["fast", "Fast"], ["smart", "Smart"]]);
    assert_eq!(all, [kept(&old), json!(["fine", "work", models, seen])]);
    let scratch = state.with_file_name("models-probe");
    let ran_in = std::fs::read_to_string(&cwd).expect("the probe ran");
    assert!(Path::new(ran_in.trim()).starts_with(&scratch), "{ran_in}");
    common::eventually("the probe closed", || {
        let listed: Value = serde_json::from_str(&ok(&dir, &["ls", "--json"])).expect("JSON");
        listed == json!([]) && !scratch.exists()
    });
    let kept = std::fs::read_to_string(&history).unwrap_or_default();
    assert!(
        !kept.contains("user_message_chunk"),
        "a prompt was sent: {kept}"
    );
}
