use std::io::BufRead as _;
use std::path::Path;
use std::process::Command;
use std::time::Duration;

use serde_json::Value;
use shed_server::proto::{EventsParams, Method};

use crate::common::{self, Server, temp_dir};
use crate::{SHED, fake_hosts, script};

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

#[test]
fn mutual_links_go_one_hop_and_neither_side_loops() {
    let root = temp_dir("mutual");
    fake_hosts(&root);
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
    let _a = Server::with_env(&root.join("a"), "3600", &env);
    let _b = Server::with_env(&root.join("b"), "3600", &env);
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
        for (dir, want) in [("a", ["lane"]), ("b", ["a/lane"])] {
            let started = shed_server::clock::now();
            let listed = names(&shed(&root, dir, &["ls"]));
            let took = started.elapsed();
            assert_eq!(listed, want, "{dir}'s ls");
            assert!(took < Duration::from_secs(10), "{dir}'s ls took {took:?}");
        }
    }

    let (on_a, on_b) = (logged(&root, "a"), logged(&root, "b"));
    assert!(on_a.iter().all(|n| n == "lane"), "a's log: {on_a:?}");
    assert!(on_b.iter().all(|n| n == "a/lane"), "b's log: {on_b:?}");
    assert!(on_a.len() < 20 && on_b.len() < 20, "{on_a:?} {on_b:?}");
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
