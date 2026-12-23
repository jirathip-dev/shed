use serde_json::{Value, json};
use shed_server::Paths;

use super::{Conn, hello, ours};
use crate::common::{Server, temp_dir};

const VALUE: &str = "bk-test-476-Hq3vN8sR2xL7pW4mZ9cJ";

fn changes(dir: &std::path::Path) -> Conn {
    let mut c = Conn::open(dir);
    c.result("hello", &ours());
    assert_eq!(c.result("changes", &json!({})), json!({}));
    c
}

fn no_part_of(line: &str, value: &str) -> bool {
    let bytes = value.as_bytes();
    bytes
        .windows(4)
        .all(|w| !line.contains(std::str::from_utf8(w).expect("ascii")))
}

#[test]
fn changes_stream_account_added_state_and_removed_by_name() {
    let dir = temp_dir("changes-accounts");
    let providers = Paths::in_dir(&dir).providers();
    std::fs::create_dir_all(&providers).expect("providers dir");
    let record =
        "id = \"fake\"\nagent = \"fake\"\nconfig_dir_var = \"FAKE_HOME\"\nstatus = \"echo in\"\n";
    std::fs::write(providers.join("fake.toml"), record).expect("write the record");
    let _server = Server::start(&dir);
    let mut stream = changes(&dir);
    let mut c = hello(&dir);
    let name = json!({"provider": "fake", "name": "c"});

    c.result("account.add", &name);
    let added =
        json!({"kind": "account_added", "provider": "fake", "name": "c", "state": "signed_out"});
    assert_eq!(stream.event(), added);
    c.result("account.status", &name);
    let ready =
        json!({"kind": "account_state", "provider": "fake", "name": "c", "state": "signed_in"});
    assert_eq!(stream.event(), ready);
    c.result("account.rm", &name);
    let removed = json!({"kind": "account_removed", "provider": "fake", "name": "c"});
    assert_eq!(stream.event(), removed);
}

#[test]
fn a_secret_change_carries_its_name_and_no_part_of_the_value() {
    let dir = temp_dir("changes-secrets");
    let _server = Server::start(&dir);
    let mut stream = changes(&dir);
    let mut c = hello(&dir);
    let name = "SHED_TEST_476_KEY";

    let (_, set, _) = c.call(1, "secret.set", &json!({"name": name, "value": VALUE}));
    if cfg!(target_os = "macos") {
        assert!(
            set.contains("Apple-issued"),
            "an unsigned build has no store: {set}"
        );
    } else {
        assert!(set.contains("\"result\""), "{set}");
        let line = stream.next();
        assert!(no_part_of(&line, VALUE), "{line}");
        let saved: Value = serde_json::from_str(&line).expect("JSON");
        assert_eq!(saved, json!({"kind": "secret_set", "name": name}));
    }
    c.result("secret.rm", &json!({"name": name}));
    let line = stream.next();
    assert!(no_part_of(&line, VALUE), "{line}");
    let removed: Value = serde_json::from_str(&line).expect("JSON");
    assert_eq!(removed, json!({"kind": "secret_removed", "name": name}));
}
