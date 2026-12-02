use serde_json::{Value, json};

use crate::common::{Server, temp_dir};
use crate::{Conn, ours};

fn introduced(dir: &std::path::Path, hello: &Value) -> Conn {
    let mut c = Conn::open(dir);
    c.result("hello", hello);
    c
}

fn error(c: &mut Conn, method: &str, params: &Value) -> String {
    let (_, line, response) = c.call(0, method, params);
    let message = response["error"]["message"].as_str();
    message
        .unwrap_or_else(|| panic!("{method} succeeded: {line}"))
        .to_owned()
}

#[test]
fn label_set_sets_changes_and_removes_labels_that_get_ls_and_events_show() {
    let dir = temp_dir("label-set");
    let _server = Server::start(&dir);
    let mut hello = ours();
    hello["client"] = json!("desktop");
    let mut c = introduced(&dir, &hello);
    let labels = json!({"issue": "7", "source": "spoofed"});
    let run = json!({"name": "t", "labels": labels, "cwd": dir, "cmd": ["sleep", "100"]});
    let started = c.result("run", &run);
    assert_eq!(started["labels"], json!({"issue": "7"}));
    assert_eq!(started["source"], "desktop");

    let set = c.result(
        "label.set",
        &json!({"name": "t", "labels": ["title=a", "pin=yes"]}),
    );
    assert_eq!(
        set["labels"],
        json!({"issue": "7", "pin": "yes", "title": "a"})
    );
    c.result(
        "label.set",
        &json!({"name": "t", "labels": ["title=b", "pin"]}),
    );
    let got = c.result("get", &json!({"name": "t"}));
    assert_eq!(got["labels"], json!({"issue": "7", "title": "b"}));
    let listed = c.result("ls", &json!({"labels": {"title": "b"}}));
    assert_eq!(listed[0]["name"], "t");

    let mut events = Conn::events(&dir, &json!({"since": 0}));
    let kinds: Vec<Value> = (0..3).map(|_| events.event()).collect();
    assert_eq!(kinds[1]["event"], "labels");
    assert_eq!(
        kinds[1]["labels"],
        json!({"issue": "7", "pin": "yes", "title": "a"})
    );
    assert_eq!(kinds[2]["labels"], json!({"issue": "7", "title": "b"}));

    for change in ["source=me", "source"] {
        let refused = error(
            &mut c,
            "label.set",
            &json!({"name": "t", "labels": [change]}),
        );
        assert!(refused.starts_with("INVALID_PARAMS: source"), "{refused}");
    }
    let refused = error(&mut c, "label.set", &json!({"name": "t", "labels": ["=v"]}));
    assert!(refused.starts_with("INVALID_PARAMS"), "{refused}");
    let mut stamped = run;
    stamped["name"] = json!("u");
    stamped["source"] = json!("me");
    let refused = error(&mut c, "run", &stamped);
    assert_eq!(refused, "INVALID_PARAMS: unknown field run.source");
    let got = c.result("get", &json!({"name": "t"}));
    assert_eq!(
        (&got["source"], &got["labels"]),
        (&json!("desktop"), &json!({"issue": "7", "title": "b"}))
    );
    let missing = error(
        &mut c,
        "label.set",
        &json!({"name": "nope", "labels": ["a=b"]}),
    );
    assert!(missing.starts_with("NO_SUCH_TERMINAL"), "{missing}");
}

#[test]
fn each_terminal_carries_the_source_its_client_named_at_hello() {
    let dir = temp_dir("label-source");
    let _server = Server::start(&dir);
    let named = |client: &str| {
        let mut hello = ours();
        hello["client"] = json!(client);
        hello
    };
    let mut tooled = ours();
    tooled["tool"] = json!({"name": "drover", "exe": "/usr/local/bin/drover"});
    let clients = [
        ("desktop", named("desktop")),
        ("cooee", named("cooee")),
        ("drover", tooled),
        ("unknown", ours()),
    ];
    for (n, (source, hello)) in clients.iter().enumerate() {
        let mut c = introduced(&dir, hello);
        let name = format!("t{n}");
        let run = json!({"name": name, "cwd": dir, "cmd": ["sleep", "100"]});
        assert_eq!(c.result("run", &run)["source"], *source);
        assert_eq!(c.result("get", &json!({"name": name}))["source"], *source);
    }
}
