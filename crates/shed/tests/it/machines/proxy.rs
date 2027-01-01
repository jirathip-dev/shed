use std::collections::BTreeSet;
use std::io::{BufRead as _, BufReader, Read as _, Write as _};
use std::os::unix::fs::PermissionsExt as _;
use std::path::Path;
use std::sync::{Arc, Mutex};

use serde_json::{Value, json};
use shed_host::Paths;

use super::{eventually, fake_hosts, fault, joins, link, net, ok, server, shed_on};
use crate::agent::FAKE;
use crate::common::{self, Server, temp_dir};

const TOKENS: [(&str, &str); 2] = [
    ("spare", "sk-fake-oat01-spare-0123456789abcdef"),
    ("work", "sk-fake-oat01-work-0123456789abcdef"),
];

type Seen = Arc<Mutex<Vec<String>>>;

fn upstream() -> (u16, Seen) {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("bound");
    let port = listener.local_addr().expect("addr").port();
    let seen = Seen::default();
    let kept = Arc::clone(&seen);
    std::thread::spawn(move || {
        for mut conn in listener.incoming().map_while(Result::ok) {
            let mut reader = BufReader::new(conn.try_clone().expect("clone"));
            let (mut head, mut length) = (String::new(), 0);
            loop {
                let mut line = String::new();
                reader.read_line(&mut line).expect("a line");
                if let Some(n) = line.to_lowercase().strip_prefix("content-length:") {
                    length = n.trim().parse().expect("a length");
                }
                if line.trim().is_empty() {
                    break;
                }
                head += &line;
            }
            reader.read_exact(&mut vec![0; length]).expect("the body");
            kept.lock().expect("seen").push(head.to_lowercase());
            let answer = "HTTP/1.1 200 OK\r\ncontent-length: 8\r\n\r\nupstream";
            conn.write_all(answer.as_bytes()).expect("answered");
        }
    });
    (port, seen)
}

fn keys(root: &Path) -> Vec<Value> {
    let list: Value = serde_json::from_str(&ok(root, &["--json", "proxy", "keys"])).expect("JSON");
    list.as_array().expect("a list").clone()
}

fn record(dir: &Path, text: &str) {
    let providers = Paths::in_dir(dir).providers();
    std::fs::create_dir_all(&providers).expect("providers dir");
    std::fs::write(providers.join("fake.toml"), text).expect("write the record");
}

fn lab(root: &Path, port: u16) -> [Server; 2] {
    let (local, remote) = (root.join("local"), root.join("remote"));
    record(
        &local,
        &format!(
            "id = \"fake\"\nagent = \"fake\"\nconfig_dir_var = \"FAKE_HOME\"\n[proxy]\n\
             upstream = \"http://127.0.0.1:{port}\"\npaths = [\"/v1/\"]\nbase_url_var = \"FAKE_BASE_URL\"\n\
             key_var = \"FAKE_KEY\"\nauth = \"authorization: Bearer {{token}}\"\n"
        ),
    );
    record(
        &remote,
        "id = \"fake\"\nagent = \"fake\"\nlimit = [\"hit your limit\"]\nresets = [\"resets \"]\n",
    );
    fake_hosts(root);
    let installed = json!({"agents": [{"id": "fake", "version": "0.1.0", "distribution": "binary",
        "cmd": [FAKE]}]});
    let remote_server = server(root, "remote");
    std::fs::write(remote.join("agents.json"), installed.to_string()).expect("agents.json");
    let local_server = server(root, "local");
    ok(root, &["machine", "add", "box", "user@box.example"]);
    for (name, token) in TOKENS {
        let file = root.join(format!("{name}.token"));
        std::fs::write(&file, token).expect("write the token");
        std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o600)).expect("chmod");
        let file = file.to_str().expect("utf-8");
        ok(
            root,
            &["account", "add", "fake", name, "--token-file", file],
        );
        std::fs::remove_file(file).expect("rm the token");
    }
    eventually(root, "the forward to box", || {
        link(root, "box")["proxy"].is_u64()
    });
    [local_server, remote_server]
}

#[test]
fn a_run_on_a_machine_gets_a_key_never_the_token_and_the_key_moves_on_a_limit_and_ends_with_it() {
    let root = temp_dir("link-proxy");
    let (port, seen) = upstream();
    let _servers = lab(&root, port);
    let cwd = root.join("remote");
    let cwd = cwd.to_str().expect("utf-8 dir");
    let run = [
        "--on",
        "box",
        "run",
        "--name",
        "a",
        "--acp",
        "fake",
        "--account",
        "auto",
        "--cwd",
        cwd,
    ];
    assert_eq!(ok(&root, &run), "box/a\n");
    let ready = [
        "wait",
        "box/a",
        "--output",
        "ACP session ready",
        "--timeout",
        "60",
    ];
    assert!(
        shed_on(&root, &ready)
            .output()
            .expect("wait")
            .status
            .success()
    );
    let key = &keys(&root)[0];
    assert_eq!(
        (&key["terminal"], &key["flow"]["state"]),
        (&json!("box/a"), &json!("in_use")),
        "{key}"
    );
    let there: Value = serde_json::from_str(&ok(&root, &["--json", "get", "box/a"])).expect("JSON");
    assert_eq!(key["run"], there["id"], "the key is bound to its run's id");
    let first = key["account"].as_str().expect("an account").to_owned();
    let token = |name: &str| TOKENS.iter().find(|t| t.0 == name).expect("a token").1;

    let proxied = |n: usize| {
        common::eventually("the proxied reply", || {
            ok(&root, &["read", "box/a"])
                .matches("proxied 200: upstream")
                .count()
                == n
        });
    };
    ok(&root, &["send", "box/a", "proxy /v1/messages"]);
    proxied(1);
    let head = seen.lock().expect("seen")[0].clone();
    let bearer = format!("authorization: bearer {}", token(&first).to_lowercase());
    assert!(head.contains(&bearer), "{head}");
    assert!(
        !head.contains("x-api-key") && !head.contains("stale-of-its-own") && !head.contains("shk-"),
        "{head}"
    );

    ok(&root, &["send", "box/a", "proxy limit"]);
    common::eventually("the key on the next account", || {
        keys(&root)[0]["account"] != first.as_str()
    });
    let next = keys(&root)[0]["account"]
        .as_str()
        .expect("an account")
        .to_owned();
    let accounts: Value =
        serde_json::from_str(&ok(&root, &["--json", "account", "ls", "fake"])).expect("JSON");
    let marked = accounts
        .as_array()
        .expect("a list")
        .iter()
        .find(|a| a["name"] == first.as_str());
    assert_eq!(
        marked.expect("the first account")["flow"]["state"],
        "switched",
        "{accounts}"
    );
    common::eventually("the go-on prompt", || {
        ok(&root, &["read", "box/a"]).contains("shed moved this session")
    });
    ok(&root, &["send", "box/a", "proxy /v1/messages"]);
    proxied(2);
    let head = seen.lock().expect("seen")[1].clone();
    assert!(
        head.contains(&format!(
            "authorization: bearer {}",
            token(&next).to_lowercase()
        )),
        "{head}"
    );

    no_token_sent(&root);
    ended_key_is_refused(&root, &seen);
}

fn no_token_sent(root: &Path) {
    let sent = net(root).1.sent();
    let sent = String::from_utf8_lossy(&sent);
    for (_, token) in TOKENS {
        assert!(!sent.contains(token), "a token reached the machine");
    }
}

fn secrets(root: &Path) -> BTreeSet<String> {
    let sent = net(root).1.sent();
    let sent = String::from_utf8_lossy(&sent);
    let keys = sent.match_indices("shk-");
    keys.map(|(at, _)| sent[at..at + 52].to_owned()).collect()
}

fn refused(root: &Path, secret: &str) {
    let relay = link(root, "box")["proxy"].as_u64().expect("the relay port");
    let mut call = std::net::TcpStream::connect(("127.0.0.1", u16::try_from(relay).unwrap()))
        .expect("the relay");
    let request =
        format!("POST /v1/messages HTTP/1.1\r\nx-api-key: {secret}\r\ncontent-length: 0\r\n\r\n");
    call.write_all(request.as_bytes()).expect("sent");
    let mut answer = String::new();
    call.read_to_string(&mut answer).expect("an answer");
    assert!(answer.starts_with("HTTP/1.1 401"), "{answer}");
}

fn ended_key_is_refused(root: &Path, seen: &Seen) {
    assert_eq!(ok(root, &["kill", "box/a"]), "box/a exited 143\n");
    common::eventually("the key ended with its terminal", || {
        let key = &keys(root)[0];
        key["flow"]["state"] == "ended" && key["flow"]["row"] == "K6"
    });
    let secrets = secrets(root);
    assert_eq!(secrets.len(), 1, "the run's key went to the machine");
    for secret in &secrets {
        refused(root, secret);
    }
    assert_eq!(
        seen.lock().expect("seen").len(),
        2,
        "an ended key never reaches upstream"
    );
}

#[test]
fn a_key_ends_with_its_terminal_not_with_one_links_guess() {
    let root = temp_dir("symptom-key");
    let (port, _seen) = upstream();
    let _servers = lab(&root, port);
    let cwd = root.join("remote");
    let cwd = cwd.to_str().expect("utf-8 dir");
    let run = [
        "--on",
        "box",
        "run",
        "--name",
        "a",
        "--acp",
        "fake",
        "--account",
        "auto",
    ];
    assert_eq!(ok(&root, &[&run[..], &["--cwd", cwd]].concat()), "box/a\n");
    common::eventually("a live key", || {
        let state = &keys(&root)[0]["flow"]["state"];
        state == "issued" || state == "in_use"
    });
    let _moved = server(&root, "moved");
    joins(&root, "new.example", "moved");
    fault(&root, "user@box.example cut\n");
    eventually(&root, "the link cut", || !super::up(&root, "box"));
    fault(&root, "user@box.example moved new.example\n");
    eventually(&root, "the link at the new address", || {
        super::up(&root, "box")
    });
    let there = crate::common::Shed::new(crate::SHED)
        .arg("--dir")
        .arg(root.join("remote"))
        .args(["get", "a"])
        .output();
    assert!(String::from_utf8_lossy(&there.expect("shed get").stdout).contains("running"));
    assert_ne!(
        keys(&root)[0]["flow"]["state"],
        "ended",
        "a still runs where it started"
    );
}

fn retried_run_moves_on_a_limit(root: &Path, name: &str, seen: &Seen) {
    let first = keys(root)[0]["account"].clone();
    let other = TOKENS.iter().find(|t| first != t.0).expect("a spare");
    ok(root, &["send", name, "proxy limit"]);
    common::eventually("every key of the run on the spare account", || {
        keys(root).iter().all(|k| k["account"] == other.0)
    });
    common::eventually("the go-on prompt", || {
        ok(root, &["read", name]).contains("shed moved this session")
    });
    ok(root, &["send", name, "proxy /v1/messages"]);
    common::eventually("the next account's reply", || {
        let read = ok(root, &["read", name]);
        read.matches("proxied 200: upstream").count() == 2
    });
    let seen = seen.lock().expect("seen");
    assert_eq!(seen.len(), 2);
    let bearer = format!("authorization: bearer {}", other.1.to_lowercase());
    assert!(seen[1].contains(&bearer), "{}", seen[1]);
}

#[test]
fn a_run_its_machine_could_not_save_keeps_its_keys_moves_on_a_limit_and_a_repeat_waits_for_the_save()
 {
    let root = temp_dir("proxy-save");
    let (port, seen) = upstream();
    let _servers = lab(&root, port);
    let cwd = root.join("remote");
    let block = cwd.join("state.json.tmp");
    common::eventually("the blocked save", || std::fs::create_dir(&block).is_ok());
    let cwd = cwd.to_str().expect("utf-8 dir");
    let run = ["--on", "box", "run", "--id", "r1", "--acp", "fake"];
    let run = [&run[..], &["--account", "auto", "--cwd", cwd]].concat();
    for _ in 0..2 {
        let out = shed_on(&root, &run).output().expect("run");
        let why = String::from_utf8_lossy(&out.stderr).into_owned();
        assert!(!out.status.success() && why.contains("NOT_SAVED"), "{why}");
    }
    std::fs::remove_dir(&block).expect("free");
    let name = ok(&root, &run);
    let name = name.trim();
    eventually(&root, "every key of the run in use", || {
        let keys = keys(&root);
        let used = |k: &Value| k["flow"]["state"] == "in_use" && k["terminal"] == name;
        keys.len() == 3 && keys.iter().all(used)
    });
    let ready = ["--output", "ACP session ready", "--timeout", "60"];
    ok(&root, &[&["wait", name], &ready[..]].concat());
    ok(&root, &["send", name, "proxy /v1/messages"]);
    common::eventually("the proxied reply", || {
        ok(&root, &["read", name]).contains("proxied 200: upstream")
    });
    retried_run_moves_on_a_limit(&root, name, &seen);

    ok(&root, &["kill", name]);
    let all_ended = |n: usize| {
        let keys = keys(&root);
        keys.len() == n && keys.iter().all(|k| k["flow"]["state"] == "ended")
    };
    eventually(&root, "every key of the run ended with it", || all_ended(3));
    assert_eq!(ok(&root, &run).trim(), name, "the ended run answers");
    eventually(&root, "a repeat of the ended run signs nothing", || {
        all_ended(4)
    });
    let secrets = secrets(&root);
    assert_eq!(secrets.len(), 4, "each call sent its own key");
    for secret in &secrets {
        refused(&root, secret);
    }
    assert_eq!(seen.lock().expect("seen").len(), 2, "none reaches upstream");
}

#[test]
fn a_second_terminal_never_takes_the_run_id_of_one_that_runs_nor_ends_its_key() {
    let root = temp_dir("proxy-id");
    let (port, seen) = upstream();
    let _servers = lab(&root, port);
    let cwd = root.join("remote");
    let cwd = cwd.to_str().expect("utf-8 dir");
    let run = |name: &str| {
        let on = ["--on", "box", "run", "--id", "r1", "--name", name];
        let run = [
            &on[..],
            &["--acp", "fake", "--account", "auto", "--cwd", cwd],
        ]
        .concat();
        shed_on(&root, &run).output().expect("run")
    };
    let first = run("first");
    assert!(first.status.success(), "{first:?}");
    let second = run("second");
    let why = String::from_utf8_lossy(&second.stderr).into_owned();
    assert!(
        !second.status.success() && why.contains("NAME_TAKEN"),
        "{why}"
    );
    assert!(why.contains("first already has the run id r1"), "{why}");
    let states = || {
        let keys = keys(&root);
        let state = |k: &Value| {
            let shown = |v: &Value| v.as_str().expect("text").to_owned();
            (shown(&k["terminal"]), shown(&k["flow"]["state"]))
        };
        keys.iter().map(state).collect::<Vec<_>>()
    };
    let key = |name: &str, state: &str| (format!("box/{name}"), state.to_owned());
    assert_eq!(states(), [key("second", "ended"), key("first", "in_use")]);
    let ready = ["--output", "ACP session ready", "--timeout", "60"];
    ok(&root, &[&["wait", "box/first"], &ready[..]].concat());
    ok(&root, &["send", "box/first", "proxy /v1/messages"]);
    common::eventually("the proxied reply", || {
        ok(&root, &["read", "box/first"]).contains("proxied 200: upstream")
    });
    assert_eq!(seen.lock().expect("seen").len(), 1);
    ok(&root, &["kill", "box/first"]);
    eventually(&root, "the key ended with its run", || {
        states() == [key("second", "ended"), key("first", "ended")]
    });
}
