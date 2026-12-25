use std::path::PathBuf;

use serde_json::{Value, json};
use shed_proto::{
    Call, Calls, Class, DriverKind, ExecuteKeys, McpTitle, Picked, Provider, Quota, Stream, Tokens,
};

fn provider() -> Provider {
    Provider {
        id: "fake".into(),
        ..Provider::default()
    }
}

fn words(list: &[&str]) -> Vec<String> {
    list.iter().map(|w| (*w).to_owned()).collect()
}

#[test]
fn a_model_goes_by_variable_then_words_then_the_session() {
    let by_var = Provider {
        model_env: Some("FAKE_MODEL".into()),
        model_args: words(&["--model", "{model}"]),
        ..provider()
    };
    let picked = by_var.pick(DriverKind::Acp, Some("m1"), None).unwrap();
    assert_eq!(picked.env, [("FAKE_MODEL".to_owned(), "m1".to_owned())]);
    assert!(picked.args.is_empty());
    let by_words = Provider {
        model_env: None,
        ..by_var.clone()
    };
    let picked = by_words.pick(DriverKind::Acp, Some("m1"), None).unwrap();
    assert_eq!(
        (picked.args, picked.session_model),
        (words(&["--model", "m1"]), None)
    );
    let picked = provider().pick(DriverKind::Acp, Some("m1"), None).unwrap();
    assert_eq!(
        picked,
        Picked {
            session_model: Some("m1".into()),
            ..Picked::default()
        }
    );
    let err = by_var
        .pick(DriverKind::Stream, Some("m1"), None)
        .unwrap_err();
    assert_eq!(err, "fake takes no model on this driver");
    let streamed = Provider {
        stream: Some(Stream {
            model: words(&["-m", "{model}"]),
            ..Stream::default()
        }),
        ..by_var
    };
    let picked = streamed.pick(DriverKind::Stream, Some("m2"), None).unwrap();
    assert_eq!(
        (picked.args, picked.env),
        (words(&["-m", "m2"]), Vec::new())
    );
}

#[test]
fn an_effort_must_be_listed_unless_the_list_is_empty_on_acp() {
    let with_words = Provider {
        efforts: words(&["high"]),
        effort_args: words(&["--effort", "{effort}"]),
        ..provider()
    };
    let picked = with_words
        .pick(DriverKind::Acp, None, Some("high"))
        .unwrap();
    assert_eq!(picked.args, words(&["--effort", "high"]));
    assert_eq!(picked.session_effort.as_deref(), Some("high"));
    let err = with_words
        .pick(DriverKind::Acp, None, Some("max"))
        .unwrap_err();
    assert_eq!(err, "fake takes no effort max on this driver");
    let listed = Provider {
        efforts: words(&["low"]),
        ..provider()
    };
    let picked = listed.pick(DriverKind::Acp, None, Some("low")).unwrap();
    assert_eq!(picked.session_effort.as_deref(), Some("low"));
    assert!(listed.pick(DriverKind::Acp, None, Some("max")).is_err());
    assert!(listed.pick(DriverKind::Stream, None, Some("low")).is_err());
    let open = provider().pick(DriverKind::Acp, None, Some("any")).unwrap();
    assert_eq!(open.session_effort.as_deref(), Some("any"));
}

#[test]
fn a_limit_line_carries_its_reset_and_the_meta_its_tokens() {
    let p = Provider {
        limit: words(&["usage limit"]),
        resets: words(&["resets at"]),
        quota: Some(Quota {
            path: words(&["usage", "turn"]),
            input: "in".into(),
            cache_read: "cr".into(),
            cache_write: "cw".into(),
            output: "out".into(),
        }),
        ..provider()
    };
    let text = "fine\nYou hit your usage limit, resets at 3pm.\nmore";
    assert_eq!(
        p.limit_hit(text),
        Some((
            "You hit your usage limit, resets at 3pm.",
            Some("3pm".to_owned())
        ))
    );
    assert_eq!(p.limit_hit("all fine"), None);
    let meta = json!({"usage": {"turn": {"in": 1, "cr": 2, "cw": 3, "out": 4}}});
    let Value::Object(meta) = meta else {
        unreachable!()
    };
    assert_eq!(
        p.tokens(&meta),
        Some(Tokens {
            input: 1,
            cache_read: 2,
            cache_write: 3,
            output: 4
        })
    );
}

#[test]
fn an_mcp_title_needs_a_server_and_a_tool() {
    let title: McpTitle = serde_json::from_value(json!("mcp__{server}__{tool}")).unwrap();
    assert_eq!(
        serde_json::to_value(&title).unwrap(),
        "mcp__{server}__{tool}"
    );
    let bad = serde_json::from_value::<McpTitle>(json!("mcp__{server}{tool}"));
    assert!(bad.is_err());
    let p = Provider {
        calls: Some(Calls {
            mcp: Some(title),
            ..Calls::default()
        }),
        ..provider()
    };
    let class = |title: &str| {
        let call = Call {
            title,
            kind: None,
            locations: &[],
            raw_input: None,
        };
        let action = p.class(&call);
        (action.class, action.subject)
    };
    assert_eq!(class("mcp__fs__read"), (Class::Tool, "fs/read".into()));
    assert_eq!(class("mcp____read"), (Class::Other, "mcp____read".into()));
    assert_eq!(class("mcp__fs__"), (Class::Other, "mcp__fs__".into()));
}

#[test]
fn each_kind_classes_a_call_and_names_its_subject() {
    let p = Provider {
        execute: Some(ExecuteKeys {
            command_keys: words(&["cmd"]),
            cwd_keys: words(&["cwd"]),
        }),
        ..provider()
    };
    let path = [PathBuf::from("/src/a.rs")];
    let input =
        json!({"cmd": ["ls", "-la"], "cwd": "/tmp", "url": "https://x.test", "command": "echo"});
    let run = |p: &Provider, kind: &str, raw: &Value| {
        let call = Call {
            title: "the title",
            kind: Some(kind),
            locations: &path,
            raw_input: Some(raw),
        };
        let a = p.class(&call);
        (a.class, a.subject, a.folder)
    };
    let at = |class| (class, "/src/a.rs".to_owned(), None);
    assert_eq!(run(&p, "read", &input), at(Class::Read));
    for kind in ["edit", "delete", "move"] {
        assert_eq!(run(&p, kind, &input), at(Class::Edit));
    }
    assert_eq!(run(&p, "search", &input), at(Class::Search));
    assert_eq!(
        run(&p, "execute", &input),
        (Class::Run, "ls -la".into(), Some("/tmp".into()))
    );
    let one = json!({"cmd": "make"});
    assert_eq!(run(&p, "execute", &one), (Class::Run, "make".into(), None));
    let neither = json!({"cmd": 7});
    assert_eq!(run(&p, "execute", &neither).1, "the title");
    assert_eq!(
        run(&provider(), "execute", &input),
        (Class::Run, "echo".into(), None)
    );
    assert_eq!(
        run(&p, "fetch", &input),
        (Class::Fetch, "https://x.test".into(), None)
    );
    assert_eq!(
        run(&p, "think", &input),
        (Class::Other, "the title".into(), None)
    );
    let titled = Provider {
        calls: Some(Calls {
            run_title: true,
            ..Calls::default()
        }),
        ..p
    };
    assert_eq!(run(&titled, "execute", &input).1, "the title");
}
