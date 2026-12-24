use std::fmt::Write as _;
use std::path::Path;

use serde_json::{Value, json};

use super::{events_until, is_state, ok, reported, shed, start_with_history, stop};
use crate::agent::FAKE;
use crate::common::{Server, temp_dir};

#[test]
fn resume_replays_the_history_once_marked_replay() {
    let dir = temp_dir("acp-resume");
    let history = dir.join("history.jsonl");
    let mut server = Server::start(&dir);
    start_with_history(&dir, "r1", &history, &[]);
    ok(
        &dir,
        &[
            "wait",
            "r1",
            "--output",
            "ACP session ready",
            "--timeout",
            "60",
        ],
    );
    for prompt in ["hi", "again"] {
        ok(&dir, &["send", "r1", prompt]);
        ok(&dir, &["wait", "r1", "--until", "done", "--timeout", "60"]);
    }
    stop(&mut server);
    let _server = Server::start(&dir);
    let info: Value = serde_json::from_str(&ok(&dir, &["get", "r1"])).expect("JSON");
    assert_eq!(
        (&info["flow"]["state"], &info["session"]["id"]),
        (&json!("done"), &json!("sess-1"))
    );
    ok(&dir, &["kill", "r1"]);
    let agent_only = json!({"sessionUpdate": "user_message_chunk",
        "content": {"type": "text", "text": "only the agent kept this"}});
    let mut kept = std::fs::read_to_string(&history).expect("the agent's history");
    writeln!(kept, "{agent_only}").expect("append");
    std::fs::write(&history, kept).expect("write the agent's history");

    start_with_history(&dir, "r2", &history, &["--resume", "sess-1"]);
    ok(
        &dir,
        &[
            "wait",
            "r2",
            "--output",
            "ACP session ready",
            "--timeout",
            "60",
        ],
    );
    ok(&dir, &["send", "r2", "more"]);
    ok(&dir, &["wait", "r2", "--until", "done", "--timeout", "60"]);
    let events: Vec<Value> = events_until(&dir, "r2", is_state("done"))
        .iter()
        .map(|l| serde_json::from_str(l).expect("JSON"))
        .collect();
    let acp: Vec<Value> = events
        .iter()
        .filter(|e| ["turn", "reply"].contains(&e["event"].as_str().unwrap_or_default()))
        .map(|e| {
            json!([
                e["event"],
                e.get("prompt").or(e.get("text")),
                e.get("replay")
            ])
        })
        .collect();
    assert_eq!(
        acp,
        [
            json!(["turn", "hi", true]),
            json!(["reply", "you said: hi", true]),
            json!(["turn", "again", true]),
            json!(["reply", "you said: again", true]),
            json!(["turn", "more", null]),
            json!(["reply", "you said: more", null]),
        ]
    );
    assert_eq!(
        ok(&dir, &["read", "r2"]),
        "> hi\nyou said: hi\n> again\nyou said: again\n> more\nyou said: more\n"
    );
}

#[test]
fn resume_is_refused_without_load_session() {
    let dir = temp_dir("acp-noload");
    let _server = Server::start(&dir);
    let run = [
        "run", "--name", "n", "--acp", "fake", "--resume", "sess-1", "--",
    ];
    ok(&dir, &[&run[..], &[FAKE]].concat());
    ok(&dir, &["wait", "n", "--until", "error", "--timeout", "60"]);
    assert_eq!(
        reported(&dir, "n"),
        json!({"state": "error", "note": "acp: the agent cannot resume a session (capability resume: no loadSession)", "from": "reported"})
    );
}

#[test]
fn agents_sessions_lists_shed_s_own_sessions_and_one_shed_never_ran_resumes_without_history() {
    let dir = temp_dir("acp-sessions");
    let _server = Server::start(&dir);
    assert_eq!(
        ok(&dir, &["agents", "sessions", "fake"]),
        "",
        "no agent installed or started"
    );
    let fake = [FAKE, "--sessions"];
    let run = [
        "run", "--name", "s2", "--acp", "fake", "--resume", "sess-2", "--",
    ];
    ok(&dir, &[&run[..], &fake].concat());
    let ready = [
        "wait",
        "s2",
        "--output",
        "ACP session ready",
        "--timeout",
        "60",
    ];
    ok(&dir, &ready);
    assert_eq!(ok(&dir, &["read", "s2"]), "", "no earlier history");
    let listed = |dir: &Path| -> Value {
        serde_json::from_str(&ok(dir, &["--json", "agents", "sessions", "fake"])).expect("JSON")
    };
    assert_eq!(
        (&listed(&dir)[0]["id"], &listed(&dir)[0]["turns"]),
        (&json!("sess-2"), &json!(0)),
        "listed from its start"
    );
    ok(&dir, &["send", "s2", "hi"]);
    ok(&dir, &["wait", "s2", "--until", "done", "--timeout", "60"]);
    let info: Value = serde_json::from_str(&ok(&dir, &["get", "s2"])).expect("JSON");
    assert_eq!(info["session"]["id"], "sess-2");
    assert_eq!(ok(&dir, &["read", "s2"]), "> hi\nyou said: hi\n");
    ok(&dir, &["kill", "s2"]);
    let listed = listed(&dir);
    let record = &listed[0];
    let transcript = dir.join("sessions/sess-2.jsonl");
    assert_eq!(
        (
            &record["agent"],
            &record["title"],
            &record["turns"],
            &record["cwd"]
        ),
        (
            &json!("fake"),
            &json!("hi"),
            &json!(1),
            &json!(std::env::current_dir().expect("cwd"))
        )
    );
    assert_eq!(record["transcript"], json!(transcript));
    let updated = record["updated"].as_u64().expect("updated");
    let cwd = std::env::current_dir().expect("cwd");
    assert_eq!(
        ok(&dir, &["agents", "sessions", "fake"]),
        format!("sess-2  {updated}  {}  hi\n", cwd.display())
    );
    assert_eq!(ok(&dir, &["agents", "sessions", "other"]), "");
}

#[test]
fn rm_closes_the_session_once_and_only_when_the_agent_can() {
    let dir = temp_dir("acp-close");
    let _server = Server::start(&dir);
    for (name, caps, want) in [
        ("c", &["--sessions"][..], Some("sess-1\n")),
        ("n", &[], None),
    ] {
        let closed = dir.join(format!("{name}.closed"));
        let fake = [FAKE, "--closed", closed.to_str().expect("utf-8")];
        let run = ["run", "--name", name, "--acp", "fake", "--"];
        ok(&dir, &[&run[..], &fake, caps].concat());
        ok(
            &dir,
            &[
                "wait",
                name,
                "--output",
                "ACP session ready",
                "--timeout",
                "60",
            ],
        );
        ok(&dir, &["send", name, "hi"]);
        ok(&dir, &["wait", name, "--until", "done", "--timeout", "60"]);
        ok(&dir, &["kill", name]);
        assert!(!closed.exists(), "{name}: closed before rm");
        let files = ["sessions/sess-1.json", "sessions/sess-1.jsonl"].map(|f| dir.join(f));
        assert!(
            files.iter().all(|f| f.exists()),
            "{name}: the session's files"
        );
        assert_eq!(ok(&dir, &["rm", name]), format!("{name} removed\n"));
        assert!(!files.iter().any(|f| f.exists()), "{name}: rm deletes them");
        assert_eq!(
            std::fs::read_to_string(&closed).ok().as_deref(),
            want,
            "{name}"
        );
        assert!(!shed(&dir, &["rm", name]).status.success());
        assert_eq!(
            std::fs::read_to_string(&closed).ok().as_deref(),
            want,
            "{name}"
        );
    }
}

fn as_desktop(dir: &Path, method: &str, params: &Value) -> Value {
    use std::io::{BufRead as _, BufReader, Write as _};
    let socket = shed_server::Paths::in_dir(dir).socket;
    let mut writer = std::os::unix::net::UnixStream::connect(socket).expect("connect");
    let mut reader = BufReader::new(writer.try_clone().expect("clone"));
    let mut hello = serde_json::to_value(shed_server::proto::Hello::ours()).expect("hello");
    hello["client"] = json!("desktop");
    let mut answer = |method: &str, params: &Value| {
        let request = json!({"jsonrpc": "2.0", "id": 0, "method": method, "params": params});
        writeln!(writer, "{request}").expect("write");
        let mut line = String::new();
        reader.read_line(&mut line).expect("read");
        let response: Value = serde_json::from_str(&line).expect("JSON");
        let result = response.get("result").cloned();
        result.unwrap_or_else(|| panic!("{method} failed: {line}"))
    };
    answer("hello", &hello);
    answer(method, params)
}

#[test]
fn a_session_record_keeps_its_terminal_s_labels_and_source_and_sessions_ls_filters_them() {
    let dir = temp_dir("acp-session-labels");
    let _server = Server::start(&dir);
    let cmd = [FAKE];
    let labels = json!({"issue": "7"});
    let run = json!({"name": "s", "labels": labels, "cwd": dir, "acp": "fake", "cmd": cmd});
    as_desktop(&dir, "run", &run);
    ok(
        &dir,
        &[
            "wait",
            "s",
            "--output",
            "ACP session ready",
            "--timeout",
            "60",
        ],
    );
    let ls = |params: Value| as_desktop(&dir, "sessions.ls", &params);
    let all = ls(json!({}));
    assert_eq!(
        (&all[0]["labels"], &all[0]["source"]),
        (&json!({"issue": "7"}), &json!("desktop")),
        "copied at run"
    );
    let set = json!({"name": "s", "labels": ["title=a"]});
    as_desktop(&dir, "label.set", &set);
    let both = json!({"issue": "7", "title": "a"});
    assert_eq!(ls(json!({}))[0]["labels"], both, "label.set updates it");
    ok(&dir, &["send", "s", "hi"]);
    ok(&dir, &["wait", "s", "--until", "done", "--timeout", "60"]);
    let all = ls(json!({}));
    assert_eq!(
        (&all[0]["labels"], &all[0]["source"], &all[0]["turns"]),
        (&both, &json!("desktop"), &json!(1)),
        "a turn keeps them"
    );
    let cli = ok(&dir, &["--json", "agents", "sessions", "fake"]);
    let cli: Value = serde_json::from_str(&cli).expect("JSON");
    assert_eq!(ls(json!({"agent": "fake"})), cli);
    for (filter, n) in [
        (
            json!({"agent": "fake", "labels": {"title": "a"}, "source": "desktop"}),
            1,
        ),
        (json!({"agent": "other"}), 0),
        (json!({"labels": {"title": "b"}}), 0),
        (json!({"source": "cooee"}), 0),
    ] {
        let found = ls(filter.clone());
        assert_eq!(found.as_array().map(Vec::len), Some(n), "{filter}");
    }
}

#[test]
fn a_resumed_session_keeps_its_labels_and_source_through_the_next_turn() {
    let dir = temp_dir("acp-resume-labels");
    let _server = Server::start(&dir);
    let cmd = json!([FAKE, "--history", dir.join("history.jsonl")]);
    let labels = json!({"issue": "7", "title": "mine"});
    let run = json!({"name": "s", "labels": labels, "cwd": dir, "acp": "fake", "cmd": cmd});
    as_desktop(&dir, "run", &run);
    super::ready(&dir, "s");
    super::first_turn(&dir, "s");
    ok(&dir, &["kill", "s"]);
    let find = json!({"labels": labels, "source": "desktop"});
    let kept = |turns: u32, when: &str| {
        let found = as_desktop(&dir, "sessions.ls", &find);
        assert_eq!(found[0]["turns"], turns, "{when}: {found}");
        assert_eq!(found[0]["labels"], labels, "{when}: {found}");
    };
    kept(1, "before");
    let relabelled = ["--label", "issue=9"];
    for (name, extra, turns) in [("plain", &[][..], 1), ("other", &relabelled, 2)] {
        start_with_history(
            &dir,
            name,
            &dir.join("history.jsonl"),
            &[&["--resume", "sess-1"], extra].concat(),
        );
        super::ready(&dir, name);
        kept(turns, name);
        super::first_turn(&dir, name);
        kept(turns + 1, name);
        ok(&dir, &["kill", name]);
    }
    as_desktop(
        &dir,
        "label.set",
        &json!({"name": "other", "labels": ["title=new"]}),
    );
    let found = as_desktop(&dir, "sessions.ls", &json!({"labels": {"title": "new"}}));
    assert_eq!(found[0]["id"], "sess-1", "label.set still updates it");
}

#[test]
fn portable_history_crosses_agents_once_without_loading_native_state() {
    let dir = temp_dir("acp-portable");
    let _server = Server::start(&dir);
    start_with_history(&dir, "src", &dir.join("portable-source.jsonl"), &[]);
    let ready = |name| {
        ok(
            &dir,
            &[
                "wait",
                name,
                "--output",
                "ACP session ready",
                "--timeout",
                "60",
            ],
        );
    };
    ready("src");
    super::first_turn(&dir, "src");
    let script = dir.join("target.py");
    let log = dir.join("received");
    std::fs::write(&script,r#"import json,sys
for line in sys.stdin:
    msg=json.loads(line)
    method=msg["method"]
    if method=="initialize": result={"protocolVersion":1,"agentCapabilities":{"loadSession":True},"authMethods":[]}
    elif method=="session/new": result={"sessionId":"fresh"}
    elif method=="session/prompt":
        with open(sys.argv[1],"a") as f: f.write(json.dumps(msg["params"]["prompt"][0]["text"])+"\n")
        result={"stopReason":"end_turn"}
    else: sys.exit(3)
    print(json.dumps({"jsonrpc":"2.0","id":msg["id"],"result":result}),flush=True)
"#).expect("portable agent fixture");
    ok(
        &dir,
        &[
            "run",
            "--name",
            "dst",
            "--acp",
            "other",
            "--portable-from",
            "sess-1",
            "--",
            "python3",
            script.to_str().expect("portable agent fixture"),
            log.to_str().expect("portable agent fixture"),
        ],
    );
    ready("dst");
    for text in ["continue", "again"] {
        ok(&dir, &["send", "dst", text]);
        super::until(&dir, "dst", "done");
    }
    let calls: Vec<String> = std::fs::read_to_string(log)
        .expect("portable agent fixture")
        .lines()
        .map(|s| serde_json::from_str(s).expect("portable agent fixture"))
        .collect();
    assert!(calls[0].contains("you said: hi"));
    assert!(calls[0].ends_with("continue"));
    assert_eq!(calls[1], "again");
    let info: Value =
        serde_json::from_str(&ok(&dir, &["get", "dst"])).expect("portable agent fixture");
    assert_eq!(info["labels"]["lineage.parent"], "sess-1");
    let path =
        shed_server::lane::sessions::transcript(&shed_server::Paths::in_dir(&dir).state, "fresh");
    let stored = std::fs::read_to_string(path).expect("portable agent fixture");
    assert!(stored.contains("continue"));
    assert!(!stored.contains("you said: hi"));
}
