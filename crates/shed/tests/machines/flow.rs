use std::path::Path;
use std::process::Command;

use serde_json::{Value, json};
use shed_server::Paths;

use crate::common::{Server, temp_dir};
use crate::{SHED, fake_hosts, ok};

fn key(id: &str, terminal: &str, run: &Value) -> Value {
    json!({"sha": id, "id": id, "terminal": terminal, "run": run, "provider": "fake",
        "account": "work", "created": 0, "state": "live",
        "flow": {"state": "issued", "since": 0, "row": ""}})
}

fn there(remote: &Path, args: &[&str]) -> Value {
    let out = Command::new(SHED)
        .arg("--dir")
        .arg(remote)
        .arg("--json")
        .args(args)
        .output()
        .expect("shed on box");
    assert!(out.status.success(), "{out:?}");
    serde_json::from_slice(&out.stdout).expect("JSON")
}

fn flow(root: &Path, name: &str) -> Value {
    let report: Value =
        serde_json::from_str(&ok(root, &["--json", "flow", "report"])).expect("JSON");
    let flows = report["flows"].as_array().expect("flows").iter();
    flows
        .into_iter()
        .find(|f| f["flow"] == name)
        .cloned()
        .unwrap_or(Value::Null)
}

fn saw(flow: &Value, fact: &str) -> bool {
    flow["never_seen"]
        .as_array()
        .is_some_and(|n| !n.contains(&json!(fact)))
}

#[test]
fn keys_and_links_read_over_the_fake_link_drive_their_flows_in_the_report() {
    let root = temp_dir("flow-shadow");
    let (local, remote) = (root.join("local"), root.join("remote"));
    fake_hosts(&root);
    let _remote = Server::start(&remote);
    let lane = there(&remote, &["run", "--name", "lane", "--", "sleep", "100"]);
    let done = there(&remote, &["run", "--name", "done", "--", "true"]);
    let gone = shed_server::clock::poll(shed_server::clock::PATIENCE, || {
        there(&remote, &["get", "done"])["flow"]["state"] == "gone"
    });
    assert!(gone, "done never went gone on box");
    let keys = json!([
        key("aaaa", "box/lane", &lane["id"]),
        key("bbbb", "box/done", &done["id"]),
        key("cccc", "old/x", &json!("r-old"))
    ]);
    let file = Paths::in_dir(&local)
        .state
        .with_file_name("proxy-keys.json");
    std::fs::create_dir_all(file.parent().expect("the state folder")).expect("the state folder");
    std::fs::write(file, keys.to_string()).expect("the keys");
    let path = format!(
        "{}:{}",
        root.join("bin").display(),
        std::env::var("PATH").unwrap()
    );
    let _local = Server::with_env(&local, "3600", &[("PATH", &path)]);
    for args in [
        ["add", "old", "old.example"],
        ["add", "old", "moved.example"],
        ["rm", "old", ""],
        ["add", "old", "old.example"],
        ["add", "box", "user@box.example"],
    ] {
        let args: Vec<&str> = args.into_iter().filter(|a| !a.is_empty()).collect();
        ok(&root, &[&["machine"][..], &args].concat());
    }
    let key_at = |id: &str| {
        let keys: Value = serde_json::from_str(&ok(&root, &["--json", "proxy", "keys"])).unwrap();
        let all = keys.as_array().expect("keys").iter();
        let key = all.into_iter().find(|k| k["id"] == id).cloned();
        key.map(|k| (k["flow"]["state"].clone(), k["state"].clone()))
    };
    let state = |s: &str, old: &str| Some((json!(s), json!(old)));
    let counted = shed_server::clock::poll(shed_server::clock::PATIENCE * 3, || {
        shed_server::clock::sleep(std::time::Duration::from_millis(500));
        let (keys, links) = (flow(&root, "key"), flow(&root, "link"));
        ["alive", "gone"].iter().all(|f| saw(&keys, f))
            && saw(&links, "dialed")
            && saw(&links, "refused")
            && key_at("bbbb") == state("ended", "ended")
    });
    assert!(counted, "the key and link facts never reached the report");
    let keys = flow(&root, "key");
    assert_eq!(keys["mode"], "drive", "{keys}");
    for row in ["K1", "K2"] {
        assert!(keys["fired"][row].is_u64(), "{row} in {keys}");
    }
    assert_eq!(keys["disagreements"], json!([]), "{keys}");
    assert_eq!(
        key_at("aaaa"),
        state("in_use", "live"),
        "its run is alive on box"
    );
    assert_eq!(
        key_at("cccc"),
        state("issued", "live"),
        "a machine that never answers ends nothing"
    );
    let links = flow(&root, "link");
    assert_eq!(links["subjects"], 2, "{links}");
    assert_eq!(links["mode"], "drive", "{links}");
    assert!(
        links["fired"]["L1"].is_u64() && links["fired"]["L2"].is_u64(),
        "{links}"
    );
    let machines = flow(&root, "machine");
    assert_eq!(machines["mode"], "drive", "{machines}");
    for fact in ["add", "change", "rm", "link_up"] {
        assert!(saw(&machines, fact), "{fact} in {machines}");
    }
    for row in ["M1", "M8", "M9", "M4"] {
        assert!(machines["fired"][row].is_u64(), "{row} in {machines}");
    }
}
