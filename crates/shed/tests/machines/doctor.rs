use serde_json::{Value, json};
use shed_client::Conn;
use shed_server::Paths;
use shed_server::proto::Method;

use crate::common::temp_dir;
use crate::linked;

#[test]
fn a_linked_client_runs_doctor_on_the_machine_it_names() {
    let root = temp_dir("doctor-link");
    let _servers = linked(&root);
    let mut client = Conn::connect(&Paths::in_dir(&root.join("local")).socket).expect("connect");
    let there: Value = client
        .call(Method::Doctor, &json!({"machine": "box"}))
        .expect("doctor on box");
    let socket = |dir: &str| Paths::in_dir(&root.join(dir)).socket.display().to_string();
    let row = json!({"check": "socket", "status": "ok", "detail": socket("remote")});
    let checks = there.as_array().expect("a list");
    assert!(checks.contains(&row), "{there}");
    let here: Value = client
        .call(Method::Doctor, &json!({}))
        .expect("doctor here");
    let row = json!({"check": "socket", "status": "ok", "detail": socket("local")});
    assert!(here.as_array().expect("a list").contains(&row), "{here}");
}
