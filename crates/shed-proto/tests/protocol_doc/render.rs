use std::fmt::Write as _;
use std::path::Path;

use serde_json::Value;
use shed_proto::{
    ErrorCode, Method, OLDEST_PROTOCOL, PROTOCOL, Request, Response, RpcError, VERSION, openrpc,
};

use crate::acp::{events, session_record};
use crate::machine::changes;
use crate::screen::screen_updates;
use crate::{example, peer};

fn line(v: &impl serde::Serialize) -> String {
    serde_json::to_string(v).unwrap()
}

fn sorted(v: Value) -> Value {
    match v {
        Value::Object(map) => {
            let mut entries: Vec<_> = map.into_iter().map(|(k, v)| (k, sorted(v))).collect();
            entries.sort_by(|a, b| a.0.cmp(&b.0));
            Value::Object(entries.into_iter().collect())
        }
        Value::Array(items) => Value::Array(items.into_iter().map(sorted).collect()),
        v => v,
    }
}

fn prose<'a>(doc: &'a Value, schema: &str) -> &'a str {
    doc["components"]["schemas"][schema]["description"]
        .as_str()
        .unwrap()
}

fn markdown() -> String {
    let doc = openrpc();
    let mut md = format!(
        "# shed protocol\n\n\
         <!-- Generated from crates/shed-proto by `SHED_BLESS=1 cargo test -p shed-proto --features schema`; do not edit. -->\n\n\
         Version: `{VERSION}`, protocol `{PROTOCOL}`, oldest served `{OLDEST_PROTOCOL}`.\n\n\
         Newline-delimited [JSON-RPC 2.0](https://www.jsonrpc.org/specification) over a Unix socket, mode 0600:\n\
         `$XDG_RUNTIME_DIR/shed.sock` (macOS: `~/Library/Caches/shed/shed.sock`). One request per line, one\n\
         response per line; a request without an `id` is a notification and gets no response.\n\n\
         Every connection starts with `hello`. Any other method first is refused with `NO_HELLO`. Each side\n\
         sends its `protocol` and the `oldest` it still speaks: a server the oldest protocol it serves, a client\n\
         the oldest server protocol it accepts. A server on protocol N serves N and N-1 for one release window,\n\
         and answers an N-1 client in N-1's shapes: its `hello` result carries `protocol` N-1 and no `oldest`.\n\
         A field a method returns is never dropped while `oldest served` still covers a protocol that had it: it\n\
         stays, or `oldest served` is raised past that protocol so the handshake refuses those clients instead\n\
         of answering in a shape they can't decode (`scripts/protocol.py` fails the change). A client before\n\
         protocol 12 still gets `state`, read off `flow`: a terminal's `running` or `exited`, an account's\n\
         `signed-out`, `ready` or `limited`, a proxy key's `live` or `ended`. One before protocol 13 gets\n\
         `used` and `size` as 0 in a `usage` whose agent has not reported them, and one before\n\
         protocol 14 gets `agents` records without `limit_errors`, a key its decoder refuses.\n\
         Another product, or ranges that don't overlap, are refused with `SHED_VERSION: client <sha> protocol\n\
         <a>-<b> / server <sha> protocol <c>-<d>; update <side>` (a peer that sends no `product` shows as\n\
         `unnamed`, no `protocol` as 0, no `oldest` as its `protocol`).\n\n\
         {}\n\n## Methods\n",
        prose(&doc, "TerminalInfo")
    );
    for (method, described) in Method::ALL
        .into_iter()
        .zip(doc["methods"].as_array().unwrap())
    {
        let (params, result) = example(method);
        let request = Request::new(1, method, sorted(params));
        let response = Response::ok(1.into(), sorted(result));
        write!(
            md,
            "\n### `{}`\n\n{}\n\n```json\n{}\n{}\n```\n",
            described["name"].as_str().unwrap(),
            described["description"].as_str().unwrap(),
            line(&request),
            line(&response)
        )
        .unwrap();
    }
    write!(md, "\n## Events\n\n{}\n\n```json\n", prose(&doc, "Event")).unwrap();
    for event in events() {
        writeln!(md, "{}", line(&event)).unwrap();
    }
    md.push_str("```\n");
    write!(md, "\n## Changes\n\n{}\n\n```json\n", prose(&doc, "Change")).unwrap();
    for change in changes() {
        writeln!(md, "{}", line(&change)).unwrap();
    }
    md.push_str("```\n");
    let record = prose(&doc, "SessionRecord");
    let record = format!("{record}\n\n```json\n{}\n```\n", line(&session_record()));
    write!(md, "\n## Session records\n\n{record}").unwrap();
    let screen = prose(&doc, "ScreenUpdate");
    write!(md, "\n## Screen updates\n\n{screen}\n\n```json\n").unwrap();
    for update in screen_updates() {
        writeln!(md, "{}", line(&update)).unwrap();
    }
    md.push_str("```\n");
    md.push_str(
        "\n## Errors\n\nAn error's `message` starts with its name: `NAME: detail`. \
         `NAME_TAKEN` and `STILL_RUNNING` add `data`, the holder's `{id, flow}`.\n\n",
    );
    md.push_str("| Code | Name |\n|---|---|\n");
    for code in ErrorCode::ALL {
        writeln!(md, "| {} | `{}` |", code.code(), code.name()).unwrap();
    }
    let refusal = Response::err(
        1.into(),
        RpcError::version(&peer("02fcf97", PROTOCOL + 2), &peer("56de739", PROTOCOL)),
    );
    write!(md, "\n```json\n{}\n```\n", line(&refusal)).unwrap();
    md
}

#[test]
fn protocol_md_matches_the_types() {
    let want = markdown();
    let have = bless("protocol.md", &want);
    assert!(
        have == want,
        "docs/protocol.md is stale; run `just generate`"
    );
}

fn bless(file: &str, want: &str) -> String {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../docs")
        .join(file);
    if std::env::var_os("SHED_BLESS").is_some() {
        std::fs::write(&path, want).unwrap();
    }
    std::fs::read_to_string(&path).unwrap_or_default()
}

fn table(doc: &Value, schema: &Value) -> bool {
    let schema = schema["anyOf"].get(0).unwrap_or(schema);
    let named = schema["$ref"].as_str().and_then(|r| r.rsplit('/').next());
    let schema = named.map_or(schema, |n| &doc["components"]["schemas"][n]);
    schema["type"] == "object" || schema.get("properties").is_some()
}

fn record_keys() -> String {
    let doc = openrpc();
    let mut md = String::from(
        "# Record keys\n\n\
         <!-- Generated from crates/shed-proto-agents/record/ by `just generate`; do not edit. -->\n\n\
         Every key of a [provider record](provider-records.md), in name order; a table key is written `[key]`. Every key is\n\
         optional. The accounts' design is [docs/architecture/accounts/](../architecture/accounts/README.md).\n\n\
         | key | what it says |\n|---|---|\n",
    );
    let keys = doc["components"]["schemas"]["Provider"]["properties"]
        .as_object()
        .unwrap();
    let mut keys: Vec<_> = keys.iter().collect();
    keys.sort_by_key(|(key, _)| *key);
    for (key, schema) in keys {
        let key = if table(&doc, schema) {
            format!("[{key}]")
        } else {
            key.clone()
        };
        let what = schema["description"].as_str().unwrap();
        writeln!(md, "| `{key}` | {what} |").unwrap();
    }
    md
}

#[test]
fn record_keys_md_matches_the_record() {
    let want = record_keys();
    let have = bless("acp/record-keys.md", &want);
    assert!(
        have == want,
        "docs/acp/record-keys.md is stale; run `just generate`"
    );
}

#[test]
fn openrpc_json_matches_the_types() {
    let have = bless("shed.openrpc.json", &format!("{:#}\n", openrpc()));
    assert!(
        serde_json::from_str::<Value>(&have).ok() == Some(openrpc()),
        "docs/shed.openrpc.json is stale; run `just generate`"
    );
}
