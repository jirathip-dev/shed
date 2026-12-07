use std::path::PathBuf;

use serde_json::{Value, json};
use shed_catalog::Catalog;
use shed_proto::{Action, Call, Class};

fn class(id: &str, title: &str, kind: Option<&str>, at: &[PathBuf], raw: &Value) -> Action {
    let record = Catalog::built_in().by_id(id).cloned().unwrap_or_default();
    let raw_input = (!raw.is_null()).then_some(raw);
    record.class(&Call {
        title,
        kind,
        locations: at,
        raw_input,
    })
}

fn action(class: Class, subject: &str, folder: Option<&str>) -> Action {
    Action {
        class,
        subject: subject.to_owned(),
        folder: folder.map(str::to_owned),
    }
}

#[test]
fn acps_kinds_read_as_classes_with_their_subjects() {
    let at = [PathBuf::from("src/a.rs"), PathBuf::from("src/b.rs")];
    let run = json!({ "command": ["cargo", "test"] });
    let fetch = json!({ "url": "https://docs.rs/csv" });
    let cases = [
        (
            "read",
            &at[..],
            &Value::Null,
            action(Class::Read, "src/a.rs", None),
        ),
        (
            "move",
            &at[..],
            &Value::Null,
            action(Class::Edit, "src/a.rs", None),
        ),
        (
            "delete",
            &at[..],
            &Value::Null,
            action(Class::Edit, "src/a.rs", None),
        ),
        (
            "search",
            &[][..],
            &Value::Null,
            action(Class::Search, "The title", None),
        ),
        (
            "execute",
            &[][..],
            &run,
            action(Class::Run, "cargo test", None),
        ),
        (
            "fetch",
            &[][..],
            &fetch,
            action(Class::Fetch, "https://docs.rs/csv", None),
        ),
        (
            "think",
            &at[..],
            &Value::Null,
            action(Class::Other, "The title", None),
        ),
    ];
    for (kind, at, raw, want) in cases {
        assert_eq!(
            class("deepseek", "The title", Some(kind), at, raw),
            want,
            "{kind}"
        );
    }
    assert_eq!(
        class("deepseek", "The title", None, &[], &Value::Null),
        action(Class::Other, "The title", None)
    );
}

#[test]
fn an_execute_calls_command_and_folder_come_from_the_records_execute_keys() {
    let cases = [
        (
            "antigravity-acp",
            json!({ "CommandLine": "cargo test", "Cwd": "/w" }),
            "cargo test",
            Some("/w"),
        ),
        (
            "claude-acp",
            json!({ "command": "cargo test", "cwd": "/w" }),
            "cargo test",
            Some("/w"),
        ),
        (
            "deepseek",
            json!({ "command": "cargo test", "cwd": "/w" }),
            "cargo test",
            None,
        ),
        (
            "deepseek",
            json!({ "CommandLine": "cargo test" }),
            "The title",
            None,
        ),
    ];
    for (id, raw, subject, folder) in cases {
        let got = class(id, "The title", Some("execute"), &[], &raw);
        assert_eq!(got, action(Class::Run, subject, folder), "{id}");
    }
}

#[test]
fn each_harness_titles_its_mcp_calls_and_commands_its_own_way() {
    let shell = json!({ "command": "/bin/zsh -lc 'cargo test -p export'", "cwd": "/w" });
    let input = json!({ "server": "cooee", "tool": "remember", "arguments": {} });
    let tool = action(Class::Tool, "cooee/remember", None);
    let cases = [
        (
            "claude-acp",
            "mcp__cooee__remember",
            None,
            json!({ "text": "q3" }),
            tool.clone(),
        ),
        (
            "codex-acp",
            "mcp.cooee.remember",
            Some("execute"),
            input,
            tool,
        ),
        (
            "codex-acp",
            "cargo test -p export",
            Some("execute"),
            shell,
            action(Class::Run, "cargo test -p export", Some("/w")),
        ),
        (
            "claude-acp",
            "mcp____remember",
            None,
            Value::Null,
            action(Class::Other, "mcp____remember", None),
        ),
        (
            "antigravity-acp",
            "mcp__cooee__remember",
            None,
            Value::Null,
            action(Class::Other, "mcp__cooee__remember", None),
        ),
    ];
    for (id, title, kind, raw, want) in cases {
        assert_eq!(class(id, title, kind, &[], &raw), want, "{id} {title}");
    }
    let subjects = |id: &str| {
        Catalog::built_in()
            .by_id(id)
            .and_then(|p| p.calls.clone())
            .is_some_and(|c| c.subjects)
    };
    assert_eq!(
        ["claude-acp", "codex-acp", "antigravity-acp", "deepseek"].map(subjects),
        [true, true, true, false]
    );
}

#[test]
fn a_bad_mcp_title_is_refused() {
    let refused = Catalog::built_in()
        .over("codex", "[calls]\nmcp = \"mcp.{tool}\"\n")
        .err()
        .unwrap_or_default();
    assert!(
        refused.contains("is not <before>{server}<between>{tool}"),
        "{refused}"
    );
}
