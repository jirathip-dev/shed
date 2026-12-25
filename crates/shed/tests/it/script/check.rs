use serde_json::{Value, json};

use super::{cli, code, error_code, guard, lines, script, skill};
use crate::common::{Server, temp_dir};

#[test]
fn check_parses_without_running() {
    let dir = temp_dir("script-check");
    let _server = Server::start(&dir);
    let run = "await shed.run({ name: 'x', cmd: ['true'] }); return 1;";
    let reply = script(&dir, &json!({ "code": run, "check": true }));
    assert_eq!(reply["result"], Value::Null);
    assert_eq!(
        (reply["calls"].clone(), reply["acting"].clone()),
        (json!(0), json!([]))
    );
    assert_eq!(
        code(&dir, "return (await shed.ls({})).length;")["result"],
        0
    );
    let bad = script(
        &dir,
        &json!({ "code": "const a = 1;\nreturn /x/;", "check": true }),
    );
    assert_eq!(
        (bad["error"]["name"].clone(), bad["error"]["line"].clone()),
        (json!("SyntaxError"), json!(2))
    );
}

#[test]
fn methods_and_describe_come_from_the_protocol() {
    let dir = temp_dir("script-methods");
    let _server = Server::start(&dir);
    let reply = code(
        &dir,
        "const m = await shed.methods(); const d = await shed.describe('read');
         return [m.find((x) => x.name === 'kill').script, m.find((x) => x.name === 'events').script, d.method.name, Object.keys(d.schemas).includes('ReadResult')];",
    );
    assert_eq!(
        reply["result"],
        json!(["guarded", "refused", "read", true]),
        "{reply}"
    );
    let refused = code(&dir, "await shed.events({}); return 1;");
    assert_eq!(error_code(&refused), "NOT_IN_SCRIPT");
}

#[test]
fn check_reports_a_syntax_error_and_makes_no_call() {
    let dir = temp_dir("script-cli-check");
    let _server = Server::start(&dir);
    guard(&dir, "allow", "run");
    let checked = cli(&dir, &["script", "--check", "-f", &skill("start.js")], "");
    let stderr = String::from_utf8_lossy(&checked.stderr);
    assert!(checked.status.success(), "{checked:?}");
    assert!(
        checked.stdout.is_empty() && stderr.starts_with("[0 calls, "),
        "{checked:?}"
    );
    let bad = cli(
        &dir,
        &["script", "--check", "-"],
        "const a = 1;\nreturn /x/;",
    );
    assert_eq!(bad.status.code(), Some(1), "{bad:?}");
    assert_eq!(
        String::from_utf8_lossy(&bad.stderr),
        "error: SyntaxError 2:8: a regex literal is not in the subset: use text.includes(…) or text.matches(pattern)\n"
    );
    assert_eq!(
        lines(&dir, "starts"),
        Vec::<String>::new(),
        "no guard was started"
    );
    assert_eq!(
        code(&dir, "return (await shed.ls({})).length;")["result"],
        0
    );
}
