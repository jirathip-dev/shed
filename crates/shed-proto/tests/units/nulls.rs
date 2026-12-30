use serde::Serialize;
use serde_json::{Value, from_value, json, to_value};
use shed_proto::{
    AgentInfo, EventKind, Install, Matched, RemoteLogin, Sample, SandboxNeeds, StatusRead, Stream,
    TerminalInfo, UsageProbe, Window, machine,
};

fn nulls(record: &impl Serialize) -> String {
    let Value::Object(fields) = to_value(record).unwrap() else {
        panic!("not an object");
    };
    let null = fields.iter().filter(|(_, v)| v.is_null());
    let mut names: Vec<_> = null.map(|(name, _)| name.as_str()).collect();
    names.sort_unstable();
    names.join(" ")
}

#[test]
fn a_none_is_sent_as_null_only_where_it_always_was() {
    let window: Window = from_value(json!({"id": "w", "used_pct": 1})).unwrap();
    let run: machine::Run = from_value(
        json!({"text": "x", "bold": false, "italic": false, "underline": false, "inverse": false}),
    )
    .unwrap();
    let terminal: TerminalInfo = from_value(json!({
        "name": "t", "id": "i", "labels": {}, "cwd": "/", "cmd": [], "keep": false,
        "created_at": 0, "size": {"rows": 1, "cols": 1},
    }))
    .unwrap();
    let status: StatusRead =
        from_value(json!({"format": "json", "signed_in": "in", "who": []})).unwrap();
    let probe: UsageProbe =
        from_value(json!({"command": "c", "fresh": 1, "hold": 1, "windows": []})).unwrap();
    let login: RemoteLogin = from_value(json!({"link": "https://", "answer": "paste"})).unwrap();
    let sent = [
        nulls(&window),
        nulls(&run),
        nulls(&terminal),
        nulls(&EventKind::Exited { code: None }),
        nulls(&AgentInfo::default()),
        nulls(&Matched::default()),
        nulls(&Stream::default()),
        nulls(&SandboxNeeds::default()),
        nulls(&Install::default()),
        nulls(&Sample::default()),
        nulls(&status),
        nulls(&probe),
        nulls(&login),
    ];
    let expected = [
        "resets_at",
        "bg fg",
        "exit pid",
        "code",
        "installed provider source",
        "auth limit resets",
        "adapter plan",
        "tmp_var",
        "live prev staged",
        "mem_level",
        "how",
        "extra",
        "code command",
    ];
    assert_eq!(sent, expected);
}

#[test]
fn a_none_in_a_tagged_variant_is_left_out() {
    let steer = json!({"event": "steer", "prompt": "p", "outcome": "joined"});
    let kind: EventKind = from_value(steer.clone()).unwrap();
    assert_eq!(to_value(kind).unwrap(), steer);
}
