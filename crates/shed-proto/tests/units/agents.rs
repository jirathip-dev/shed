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
fn a_reply_is_a_limit_only_when_its_last_line_starts_with_the_message() {
    let p = Provider {
        limit: words(&["hit your usage limit", "Usage limit reached"]),
        limit_errors: Some(words(&["usageLimitExceeded"])),
        resets: words(&["try again at "]),
        ..provider()
    };
    let at = |text: &str| p.limit_reply(text, 1_000).map(|(_, at)| at);
    let three = Some(Some("3 PM".to_owned()));
    for text in [
        "You've hit your usage limit. Upgrade or try again at 3 PM.",
        "You\u{2019}ve hit your usage limit, try again at 3 PM.\n\n",
        "Half of an answer\n\n  You have hit your usage limit, try again at 3 PM.",
        "Usage limit reached, try again at 3 PM",
    ] {
        assert_eq!(at(text), three, "{text}");
    }
    for text in [
        "",
        "\n",
        "all fine",
        "1. The text \"You've hit your usage limit.\" is wrong.\n\nVERDICT: FAIL",
        "You've hit your usage limit.\n\nThat is the line the parser looks for.",
        "The page now says You've hit your usage limit.",
        "\"You've hit your usage limit.\"",
        "> You've hit your usage limit.",
        "- You've hit your usage limit.",
        "```\nYou've hit your usage limit.\n```",
        "usageLimitExceeded",
    ] {
        assert_eq!(at(text), None, "{text}");
    }
    let error = |text: &str| p.limit_error(text, 1_000).map(|(_, at)| at);
    assert_eq!(
        error("usageLimitExceeded\nsaid: You've hit your usage limit, try again at 3 PM."),
        three
    );
    for text in [
        "You've hit your usage limit.\nUsage limit reached, try again at 3 PM.",
        "try again at the desk\nusageLimitExceeded\nUsage limit reached, try again at 3 PM.",
        "usageLimitExceeded\nPlease try again at 3 PM.",
        "usageLimitExceeded, try again at 3 PM.",
        "You've hit your usage limit, try again at \nUsage limit reached, try again at 3 PM.",
        "usageLimitExceeded, try again at .\ntry again at \"\ntry again at 3 PM.",
    ] {
        assert_eq!(error(text), three, "{text}");
    }
    assert_eq!(
        error("You've hit your usage limit.\ntry again at the desk"),
        Some(None)
    );
    assert_eq!(error("no more\nusageLimitExceeded"), Some(None));
    assert_eq!(error("usageLimitExceeded\ntry again at "), Some(None));
    assert_eq!(error("Internal error"), None);
}

#[test]
fn an_errors_reset_is_the_first_readable_one_ahead_else_the_first_told() {
    let p = Provider {
        limit: words(&["hit your usage limit"]),
        limit_errors: Some(words(&["usageLimitExceeded"])),
        resets: words(&["try again at ", "try again in "]),
        ..provider()
    };
    let error = |text: &str| p.limit_error(text, 1_000).and_then(|(_, at)| at);
    let (soon, past) = ("1970-01-02T00:00:00Z", "1970-01-01T00:00:01Z");
    for text in [
        format!("usageLimitExceeded: try again in a moment.\ntry again at {soon}."),
        format!(
            "hit your usage limit, try again in a moment.\nusageLimitExceeded\ntry again at {soon}"
        ),
        format!(
            "hit your usage limit, try again at noon\nhit your usage limit, try again at {soon}"
        ),
        format!("usageLimitExceeded, try again at {past}\ntry again at {soon}"),
    ] {
        assert_eq!(error(&text).as_deref(), Some(soon), "{text}");
    }
    for (text, label) in [
        (
            format!("usageLimitExceeded, try again at 3:05 PM.\ntry again at {past}"),
            "3:05 PM",
        ),
        (
            format!("usageLimitExceeded, try again at {past} or try again at 3 PM."),
            "3 PM",
        ),
        (
            "usageLimitExceeded, try again in 4 hours. INTERNAL".to_owned(),
            "in 4 hours",
        ),
    ] {
        assert_eq!(error(&text).as_deref(), Some(label), "{text}");
    }
    for text in [
        format!("usageLimitExceeded, try again at {past}"),
        "usageLimitExceeded\ntry again at the help desk. INTERNAL".to_owned(),
        "hit your usage limit, try again in a moment. INTERNAL".to_owned(),
        format!("hit your usage limit, try again in a moment.\ntry again at {soon}"),
    ] {
        assert!(p.limit_error(&text, 1_000).is_some(), "{text}");
        assert_eq!(error(&text), None, "{text}");
    }
}

#[test]
fn a_reset_keeps_its_in_and_is_looked_for_after_every_marker() {
    let p = Provider {
        limit: words(&["hit your usage limit"]),
        resets: words(&["try again at ", "try again in "]),
        ..provider()
    };
    let soon = "1970-01-02T00:00:00Z";
    for (told, at) in [
        ("try again in 2h 5m.".to_owned(), Some("in 2h 5m")),
        ("try again in 2h 5m or upgrade".to_owned(), Some("in 2h 5m")),
        (
            format!("try again at noon or try again at {soon}"),
            Some(soon),
        ),
        (
            format!("try again in 5m or try again at {soon}"),
            Some("in 5m"),
        ),
        ("try again at 1970-01-01T00:00:01Z".to_owned(), None),
        ("try again in ".to_owned(), None),
    ] {
        let line = format!("You've hit your usage limit, {told}");
        let (reply, error) = (p.limit_reply(&line, 1_000), p.limit_error(&line, 1_000));
        for hit in [reply, error] {
            assert_eq!(hit.expect("a limit").1.as_deref(), at, "{told}");
        }
    }
    let line = "You've hit your usage limit, try again at noon.";
    let hit = p.limit_reply(line, 1_000);
    assert_eq!(hit, Some((line, Some("noon".to_owned()))));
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
