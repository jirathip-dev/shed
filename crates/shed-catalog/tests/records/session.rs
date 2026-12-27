use serde_json::{Value, json};
use shed_catalog::Catalog;
use shed_proto::{AgentInfo, Builtin, Calls, Channel, Class, Gap, Provider, Setup, Want};

const ALL: &[Builtin] = &Builtin::ALL;

fn setup(id: &str, off: &[Builtin]) -> Setup {
    let record = Catalog::built_in().by_id(id).cloned().unwrap_or_default();
    record.session(&Want {
        brief: Some("B"),
        off: Some(off),
        hide: true,
        ask: true,
    })
}

fn env(setup: &Setup) -> Vec<(String, Value)> {
    let parse = |v: &str| serde_json::from_str(v).unwrap_or_else(|_| Value::from(v));
    setup
        .env
        .iter()
        .map(|(k, v)| (k.clone(), parse(v)))
        .collect()
}

const KEPT: [&str; 13] = [
    "Read",
    "Write",
    "Edit",
    "NotebookEdit",
    "Glob",
    "Grep",
    "Bash",
    "TaskStop",
    "TodoWrite",
    "TaskCreate",
    "TaskGet",
    "TaskUpdate",
    "TaskList",
];

fn claude_meta(tools: &[&str], memory: bool, ask: &[&str]) -> Value {
    json!({
        "systemPrompt": { "append": "B", "excludeDynamicSections": true },
        "claudeCode": { "options": {
            "settingSources": ["project", "local"],
            "strictMcpConfig": true,
            "tools": tools,
            "settings": {
                "claudeMdExcludes": ["{/Users/*,/home/*,/root}/.claude/{CLAUDE.md,rules/**}"],
                "autoMemoryEnabled": memory,
                "permissions": {
                    "defaultMode": "default",
                    "disableAutoMode": "disable",
                    "disableBypassPermissionsMode": "disable",
                    "ask": ask,
                },
            },
        } },
    })
}

#[test]
fn claude_gets_the_options_cooee_sends_today_and_no_gap() {
    let asks = [
        "Read",
        "Write",
        "Edit",
        "NotebookEdit",
        "Glob",
        "Grep",
        "Bash",
    ];
    let off = setup("claude-acp", ALL);
    assert_eq!(off.meta, Some(claude_meta(&KEPT, false, &asks)));
    assert_eq!(
        (off.env.len(), off.brief, off.gaps.len()),
        (0, Channel::System, 0)
    );

    let mut tools = KEPT.to_vec();
    tools.extend(["WebSearch", "WebFetch", "Agent", "Workflow", "Skill"]);
    let mut ask = asks.to_vec();
    ask.extend(["WebSearch", "WebFetch"]);
    let on = setup("claude-acp", &[]);
    assert_eq!(on.meta, Some(claude_meta(&tools, true, &ask)));
    assert_eq!(on.gaps, []);
}

#[test]
fn codex_gets_its_config_variable_and_names_what_it_cannot_be_told() {
    let config = |on: bool| {
        json!({
            "developer_instructions": "B",
            "tools": { "web_search": on },
            "features": { "multi_agent": on, "memories": on },
            "skills": { "bundled": { "enabled": on } },
            "approval_policy": "on-request",
        })
    };
    let gaps = [
        Gap::PersonalSetup,
        Gap::Silent(Class::Read),
        Gap::Silent(Class::Search),
        Gap::Silent(Class::Run),
    ];
    for (off, on) in [(ALL, false), (&[][..], true)] {
        let s = setup("codex-acp", off);
        let want = vec![
            ("CODEX_CONFIG".to_owned(), config(on)),
            ("INITIAL_AGENT_MODE".to_owned(), json!("read-only")),
        ];
        assert_eq!(
            (env(&s), s.meta.as_ref(), s.brief),
            (want, None, Channel::System)
        );
        assert_eq!(s.gaps, gaps);
    }
}

#[test]
fn antigravity_drops_tools_and_names_its_built_ins_and_silent_classes() {
    let meta = |dropped: &[&str]| {
        json!({ "antigravity": {
            "systemPrompt": { "append": "B" },
            "disabledTools": dropped,
        } })
    };
    let off = setup("antigravity-acp", ALL);
    let dropped = [
        "search_web",
        "read_url_content",
        "invoke_subagent",
        "run_workflow",
    ];
    assert_eq!(
        (off.meta, off.brief),
        (Some(meta(&dropped)), Channel::System)
    );
    assert_eq!(
        off.gaps,
        [
            Gap::PersonalSetup,
            Gap::StillOn(Builtin::Memory),
            Gap::StillOn(Builtin::Skills),
            Gap::Silent(Class::Read),
            Gap::Silent(Class::Search),
        ]
    );
    let on = setup("antigravity-acp", &[]);
    assert_eq!(on.meta, Some(meta(&[])));
    assert_eq!(
        on.gaps,
        [
            Gap::PersonalSetup,
            Gap::Silent(Class::Read),
            Gap::Silent(Class::Search),
            Gap::Silent(Class::Fetch),
        ]
    );
    let browser = setup("antigravity-acp", &[Builtin::Browser]);
    assert!(
        browser.gaps.contains(&Gap::StillOn(Builtin::Browser)),
        "{:?}",
        browser.gaps
    );
}

#[test]
fn a_want_of_hide_alone_gives_drovers_three_options_and_nothing_else() {
    let record = Catalog::built_in()
        .by_id("claude-acp")
        .cloned()
        .unwrap_or_default();
    let hide = record.session(&Want {
        hide: true,
        ..Want::default()
    });
    let options = json!({
        "settingSources": ["project", "local"],
        "strictMcpConfig": true,
        "settings": { "claudeMdExcludes": ["{/Users/*,/home/*,/root}/.claude/{CLAUDE.md,rules/**}"] },
    });
    assert_eq!(
        hide.meta,
        Some(json!({ "claudeCode": { "options": options } }))
    );
    assert_eq!((hide.env.len(), hide.gaps.len()), (0, 0));
}

#[test]
fn a_record_without_a_session_sets_nothing_and_reports_every_gap() {
    let plain = Catalog::built_in()
        .by_id("deepseek")
        .cloned()
        .unwrap_or_default();
    let s = plain.session(&Want {
        brief: Some("B"),
        off: Some(&[Builtin::Web]),
        hide: true,
        ask: true,
    });
    let mut gaps = vec![Gap::PersonalSetup, Gap::StillOn(Builtin::Web)];
    gaps.extend(Class::ALL.map(Gap::Silent));
    assert_eq!(
        (s.meta, s.env.len(), s.brief, s.gaps),
        (None, 0, Channel::FirstPrompt, gaps)
    );
}

#[test]
fn a_host_file_replaces_the_session_table_and_bad_tables_are_refused() {
    let catalog = Catalog::built_in();
    let over = "[session.brief]\nat = \"env.BRIEF\"\n";
    let record = catalog.clone().over("claude", over).ok();
    let s = record
        .and_then(|c| c.by_id("claude-acp").cloned())
        .unwrap_or_default();
    let got = s.session(&Want {
        brief: Some("B"),
        hide: true,
        ..Want::default()
    });
    assert_eq!(
        (got.meta, got.env, got.gaps),
        (
            None,
            vec![("BRIEF".to_owned(), "B".to_owned())],
            vec![Gap::PersonalSetup]
        )
    );
    let refused = |row: &str| {
        catalog
            .clone()
            .over("claude", row)
            .err()
            .unwrap_or_default()
    };
    let cases = [
        (
            "[session.builtins]\nbrowser = { with = \"web\" }\n",
            "has no switch of its own",
        ),
        (
            "[session.builtins]\nweb = { tools = [\"W\"] }\n",
            "there is no [session.tools]",
        ),
        (
            "[session.builtins]\nweb = { flag = \"env.WEB\" }\n",
            "env.WEB is a variable and takes text only",
        ),
        (
            "[session.brief]\nat = \"env.C\"\n[session.ask.set]\n\"env.C.a\" = 1\n",
            "env.C is set both as text and as an object",
        ),
        ("[session.brief]\nat = \"meta\"\n", "is not meta.<path>"),
    ];
    for (row, why) in cases {
        let e = refused(row);
        assert!(e.starts_with("claude: ") && e.contains(why), "{row}: {e}");
    }
}

#[test]
fn a_record_an_older_server_serves_takes_its_tables_from_the_built_in_one() {
    let built_in = Catalog::built_in()
        .by_id("codex-acp")
        .cloned()
        .unwrap_or_default();
    let mut old = built_in.clone();
    (old.session, old.calls, old.limit_errors) = (None, None, None);
    let info = |provider: Provider| AgentInfo {
        id: "codex-acp".to_owned(),
        provider: Some(provider),
        ..AgentInfo::default()
    };
    let served = Catalog::served(&[info(old)]);
    let got = served.by_id("codex-acp");
    assert_eq!(
        got.map(|p| (&p.session, &p.calls, &p.limit_errors)),
        Some((&built_in.session, &built_in.calls, &built_in.limit_errors))
    );
    assert!(built_in.session.is_some() && built_in.calls.is_some());
    assert!(built_in.limit_errors.is_some());

    let mut own = built_in.clone();
    own.calls = Some(Calls::default());
    own.limit_errors = Some(Vec::new());
    let served = Catalog::served(&[info(own)]);
    let got = served.by_id("codex-acp");
    assert_eq!(
        got.map(|p| (p.calls.clone(), p.limit_errors.clone())),
        Some((Some(Calls::default()), Some(Vec::new())))
    );
}
