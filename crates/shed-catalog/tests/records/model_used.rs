use serde_json::{Value, json};
use shed_proto::ModelUsed;

use super::record;

#[test]
fn claudes_usage_update_names_the_model_and_its_own_messages_name_none() {
    let claude = record("claude").model_used.expect("a source");
    let update = json!({"sessionUpdate": "usage_update", "used": 20917, "size": 1_000_000,
        "_meta": {"_claude/origin": {"kind": "human"}, "_claude/model": "claude-haiku-5-5"}});
    assert_eq!(claude.read(&update), Some("claude-haiku-5-5"));
    assert!(claude.is_model("claude-haiku-5-5"));
    assert!(!claude.is_model("<synthetic>"));
    let sent = [
        "codex",
        "gemini",
        "copilot-365",
        "deepseek",
        "antigravity-acp",
    ];
    assert!(sent.iter().all(|agent| record(agent).model_used.is_none()));
}

#[test]
fn only_the_named_update_s_own_path_is_read_and_a_subagent_s_is_not() {
    let words = |w: &[&str]| w.iter().map(|&w| w.to_owned()).collect();
    let record = ModelUsed {
        update: "said".into(),
        path: words(&["made-up", "by"]),
        subagent: words(&["made-up", "under"]),
        ignore: words(&["itself"]),
    };
    let update =
        |kind: &str, meta: Value| json!({"sessionUpdate": kind, "_meta": {"made-up": meta}});
    let read = |update: Value| record.read(&update).map(str::to_owned);
    assert_eq!(
        read(update("said", json!({"by": "m-1"}))).as_deref(),
        Some("m-1")
    );
    let top = json!({"by": "m-1", "under": null});
    assert_eq!(read(update("said", top)).as_deref(), Some("m-1"));
    for none in [
        update("said", json!({"by": "m-1", "under": "call-1"})),
        update("other", json!({"by": "m-1"})),
        update("said", json!({"by": 7})),
        update("said", json!("m-1")),
        json!({"sessionUpdate": "said"}),
        json!({"sessionUpdate": "said", "_meta": null}),
        json!([]),
    ] {
        assert_eq!(read(none.clone()), None, "{none}");
        assert_eq!(ModelUsed::default().read(&none), None);
    }
    assert_eq!(
        ["m-1", "itself", ""].map(|m| record.is_model(m)),
        [true, false, false]
    );
}
