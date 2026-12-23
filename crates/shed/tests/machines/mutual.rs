use std::io::BufRead as _;
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::Duration;

use serde_json::Value;
use shed_server::proto::{EventsParams, Method};

use super::{SHED, fake_hosts, fault, script};
use crate::common::{self, Server, temp_dir};

fn shed(root: &Path, dir: &str, args: &[&str]) -> Value {
    let path = std::env::var("PATH").unwrap_or_default();
    let out = Command::new(SHED)
        .arg("--dir")
        .arg(root.join(dir))
        .arg("--json")
        .args(args)
        .env("PATH", format!("{}:{path}", root.join("bin").display()))
        .output()
        .expect("shed runs");
    assert!(out.status.success(), "shed {dir} {args:?}: {out:?}");
    serde_json::from_slice(&out.stdout).unwrap_or(Value::Null)
}

fn link(root: &Path, dir: &str, machine: &str) -> Value {
    let list = shed(root, dir, &["machine", "ls"]);
    let list = list.as_array().expect("a list").iter();
    list.into_iter()
        .find(|m| m["name"] == machine)
        .map_or(Value::Null, |m| m["link"].clone())
}

fn names(list: &Value) -> Vec<String> {
    let list = list.as_array().expect("a list").iter();
    list.map(|t| t["name"].as_str().expect("a name").to_owned())
        .collect()
}

fn logged(root: &Path, dir: &str) -> Vec<String> {
    let socket = shed_server::Paths::in_dir(&root.join(dir)).socket;
    let mut client = shed_client::Conn::connect(&socket).expect("connect");
    let params = EventsParams {
        since: Some(0),
        ..EventsParams::default()
    };
    let _: Value = client.call(Method::Events, &params).expect("events");
    let (reader, _writer) = client.split();
    let timeout = Some(Duration::from_secs(2));
    reader.get_ref().set_read_timeout(timeout).expect("timeout");
    let lines = reader.lines().map_while(Result::ok).take(1_000);
    let events = lines.filter_map(|l| serde_json::from_str::<Value>(&l).ok());
    events
        .filter_map(|e| e["name"].as_str().map(str::to_owned))
        .collect()
}

fn answers(root: &Path, dir: &str, within: Duration) -> Option<Value> {
    let path = std::env::var("PATH").unwrap_or_default();
    let mut child = Command::new(SHED)
        .arg("--dir")
        .arg(root.join(dir))
        .args(["--json", "machine", "ls"])
        .env("PATH", format!("{}:{path}", root.join("bin").display()))
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .expect("shed runs");
    if !shed_server::clock::poll(within, || child.try_wait().ok().flatten().is_some()) {
        child.kill().ok();
        child.wait().ok();
        return None;
    }
    let out = child.wait_with_output().expect("shed ends");
    serde_json::from_slice(&out.stdout).ok()
}

fn pair(root: &Path) -> [Server; 2] {
    fake_hosts(root);
    for dir in ["a", "b"] {
        let home = root.join(dir);
        script(
            &root.join(format!("{dir}.example/shed")),
            &format!("exec '{SHED}' --dir '{}' \"$@\"\n", home.display()),
        );
    }
    let path = format!(
        "{}:{}",
        root.join("bin").display(),
        std::env::var("PATH").unwrap_or_default()
    );
    let env = [("PATH", path.as_str())];
    ["a", "b"].map(|dir| Server::with_env(&root.join(dir), "3600", &env))
}

#[test]
fn bug_504_links_that_come_up_together_never_lock_both_servers() {
    let seed: toml::Table = toml::from_str(include_str!(
        "../../../shed-server/tests/seeds/bug-504.toml"
    ))
    .expect("seed");
    let number = |key: &str| {
        let n = seed[key].as_integer().and_then(|n| u64::try_from(n).ok());
        n.expect("a number")
    };
    let root = temp_dir("mutual-together");
    let _servers = pair(&root);
    fault(&root, "* hang\n");
    shed(&root, "a", &["machine", "add", "b", "b.example"]);
    shed(&root, "b", &["machine", "add", "a", "a.example"]);
    common::eventually("both dials held", || {
        let log = std::fs::read_to_string(root.join("bin/ssh.log")).unwrap_or_default();
        log.contains("a.example") && log.contains("b.example")
    });
    fault(&root, &format!("* latency {}\n", number("latency_ms")));
    let within = Duration::from_secs(number("answer_secs"));
    let mut answering = true;
    let up = shed_server::clock::poll(Duration::from_secs(number("up_secs")), || {
        let both = ["a", "b"].map(|dir| answers(&root, dir, within));
        answering = both.iter().all(Option::is_some);
        let up = |list: &Value| {
            let state = &list[0]["link"]["flow"]["state"];
            state == "up" || state == "slow"
        };
        !answering || both.iter().flatten().all(up)
    });
    assert!(
        answering,
        "a server stopped answering as both links came up"
    );
    assert!(up, "both links up");
}

#[test]
fn bug_486_mutual_links_go_one_hop_and_neither_side_loops() {
    let seed: toml::Table = toml::from_str(include_str!(
        "../../../shed-server/tests/seeds/bug-486.toml"
    ))
    .expect("seed");
    let want = |key: &str| -> Vec<String> {
        let names = seed[key].as_array().expect("a list").iter();
        names
            .map(|n| n.as_str().expect("a name").to_owned())
            .collect()
    };
    let (want_a, want_b) = (want("on_a"), want("on_b"));
    let root = temp_dir("mutual");
    let _servers = pair(&root);
    shed(&root, "a", &["machine", "add", "b", "b.example"]);
    shed(&root, "b", &["machine", "add", "a", "a.example"]);
    common::eventually("both links up", || {
        link(&root, "a", "b")["flow"]["state"] == "up"
            && link(&root, "b", "a")["flow"]["state"] == "up"
    });
    let since = [
        link(&root, "a", "b")["flow"]["since"].clone(),
        link(&root, "b", "a")["flow"]["since"].clone(),
    ];

    shed(&root, "a", &["run", "--name", "lane", "--", "sleep", "100"]);
    common::eventually("a/lane on b", || {
        names(&shed(&root, "b", &["ls"])).contains(&"a/lane".to_owned())
    });
    for _ in 0..3 {
        for (dir, want) in [("a", &want_a), ("b", &want_b)] {
            let started = shed_server::clock::now();
            let listed = names(&shed(&root, dir, &["ls"]));
            let took = started.elapsed();
            assert_eq!(&listed, want, "{dir}'s ls");
            assert!(took < Duration::from_secs(10), "{dir}'s ls took {took:?}");
        }
    }

    let (on_a, on_b) = (logged(&root, "a"), logged(&root, "b"));
    assert!(on_a.iter().all(|n| want_a.contains(n)), "a's log: {on_a:?}");
    assert!(on_b.iter().all(|n| want_b.contains(n)), "b's log: {on_b:?}");
    let most = seed["max_events"].as_integer().expect("a count");
    let few = |log: &[String]| i64::try_from(log.len()).is_ok_and(|n| n < most);
    assert!(few(&on_a) && few(&on_b), "{on_a:?} {on_b:?}");
    let after = [link(&root, "a", "b"), link(&root, "b", "a")];
    for (link, since) in after.iter().zip(&since) {
        assert_eq!(
            (&link["flow"]["state"], &link["flow"]["since"]),
            (&"up".into(), since),
            "no cut: {link}"
        );
    }
    shed(&root, "a", &["kill", "lane"]);
}
