use std::collections::BTreeMap;

use shed_proto::script::Access;
use shed_proto::{
    AcpSession, Capabilities, Cost, LoginAnswer, McpServerEntry, ModelsParams, RemoteLogin,
    SecretSet, SeenModels, SessionRecord, SessionsLsParams, Tokens, UsageDay, UsageParams,
};

fn day(day: &str, account: &str, agent: &str) -> UsageDay {
    UsageDay {
        day: day.into(),
        provider: "fake".into(),
        account: account.into(),
        agent: agent.into(),
        tokens: Tokens::default(),
        cost: Cost::of(None),
    }
}

#[test]
fn usage_params_keep_the_range_and_every_filter() {
    let mut params = UsageParams {
        from: "2026-12-01".into(),
        to: "2026-12-31".into(),
        account: Some("work".into()),
        agent: Some("a".into()),
    };
    assert!(params.keeps(&day("2026-12-01", "work", "a")));
    assert!(params.keeps(&day("2026-12-31", "work", "a")));
    assert!(!params.keeps(&day("2026-11-30", "work", "a")));
    assert!(!params.keeps(&day("2027-01-01", "work", "a")));
    assert!(!params.keeps(&day("2026-12-05", "home", "a")));
    assert!(!params.keeps(&day("2026-12-05", "work", "b")));
    params.account = None;
    params.agent = None;
    assert!(params.keeps(&day("2026-12-05", "home", "b")));
}

#[test]
fn session_and_model_filters_need_every_given_field() {
    let record = SessionRecord {
        agent: "a".into(),
        source: Some("drover".into()),
        labels: BTreeMap::from([("lane".into(), "1".into())]),
        ..SessionRecord::default()
    };
    let mut ls = SessionsLsParams {
        agent: Some("a".into()),
        source: Some("drover".into()),
        labels: BTreeMap::from([("lane".into(), "1".into())]),
    };
    assert!(ls.keeps(&record));
    for broken in [
        SessionsLsParams {
            agent: Some("b".into()),
            ..ls.clone()
        },
        SessionsLsParams {
            source: Some("cooee".into()),
            ..ls.clone()
        },
        SessionsLsParams {
            labels: BTreeMap::from([("lane".into(), "2".into())]),
            ..ls.clone()
        },
    ] {
        assert!(!broken.keeps(&record), "{broken:?}");
    }
    ls = SessionsLsParams::default();
    assert!(ls.keeps(&record));
    let seen = SeenModels {
        agent: "a".into(),
        account: "work".into(),
        ..SeenModels::default()
    };
    let both = ModelsParams {
        agent: Some("a".into()),
        account: Some("work".into()),
    };
    assert!(both.keeps(&seen));
    assert!(ModelsParams::default().keeps(&seen));
    let wrong_agent = ModelsParams {
        agent: Some("b".into()),
        ..both.clone()
    };
    let wrong_account = ModelsParams {
        account: Some("home".into()),
        ..both
    };
    assert!(!wrong_agent.keeps(&seen));
    assert!(!wrong_account.keeps(&seen));
}

#[test]
fn the_cache_is_warm_strictly_inside_its_lifetime() {
    let session = AcpSession {
        turn_ended: Some(1_000),
        cache_lifetime: Some(300),
        ..AcpSession::default()
    };
    assert_eq!(session.cache_warm(1_299), Some(true));
    assert_eq!(session.cache_warm(1_300), Some(false));
    assert_eq!(session.cache_warm(900), Some(true));
    let no_turn = AcpSession {
        turn_ended: None,
        ..session.clone()
    };
    assert_eq!(no_turn.cache_warm(1_000), None);
}

#[test]
fn known_capabilities_cover_the_ones_below_and_unknown_ones_stay_off_the_wire() {
    let top = Capabilities {
        images: Some(false),
        ..Capabilities::default()
    };
    let below = Capabilities {
        images: Some(true),
        fork: Some(true),
        ..Capabilities::default()
    };
    let merged = top.over(below);
    assert_eq!((merged.images, merged.fork), (Some(false), Some(true)));
    let bare = serde_json::to_value(AcpSession::default()).unwrap();
    assert!(bare.get("capabilities").is_none(), "{bare}");
    let known = AcpSession {
        capabilities: top,
        ..AcpSession::default()
    };
    let wire = serde_json::to_value(known).unwrap();
    assert_eq!(wire["capabilities"]["images"], false);
}

#[test]
fn tokens_add_each_kind_and_saturate() {
    let a = Tokens {
        input: 1,
        cache_read: 2,
        cache_write: 3,
        output: u64::MAX,
    };
    let b = Tokens {
        input: 10,
        cache_read: 20,
        cache_write: 30,
        output: 1,
    };
    let sum = a.plus(b);
    assert_eq!(
        (sum.input, sum.cache_read, sum.cache_write, sum.output),
        (11, 22, 33, u64::MAX)
    );
}

#[test]
fn a_remote_login_reads_its_link_and_the_code_under_its_marker() {
    let login = RemoteLogin {
        command: None,
        link: "https://login.test/".into(),
        code: Some("Your code".into()),
        answer: LoginAnswer::Paste,
    };
    let screen = "Open https://login.test/a?b=1 now\nYour code:\n\n  ABCD-1234 then\nmore";
    assert_eq!(
        login.read(screen),
        Some(("https://login.test/a?b=1".into(), Some("ABCD-1234".into())))
    );
    assert_eq!(
        login.read("Open https://login.test/x\nno marker"),
        Some(("https://login.test/x".into(), None))
    );
    assert_eq!(login.read("Your code:\nABCD"), None);
}

#[test]
fn access_names_and_a_secret_debug_without_its_value() {
    let names = [Access::Read, Access::Guarded, Access::Refused].map(Access::name);
    assert_eq!(names, ["read", "guarded", "refused"]);
    let set = SecretSet {
        name: "TOKEN".into(),
        scope: None,
        value: "hunter2".into(),
    };
    let shown = format!("{set:?}");
    assert!(shown.starts_with("SecretSet { name: \"TOKEN\""), "{shown}");
    assert!(!shown.contains("hunter2"), "{shown}");
}

#[test]
fn a_host_mcp_server_is_enabled_unless_it_says_not() {
    let on: McpServerEntry =
        serde_json::from_str(r#"{"name":"x","type":"stdio","command":"y"}"#).unwrap();
    assert!(on.enabled);
    let off: McpServerEntry =
        serde_json::from_str(r#"{"name":"x","type":"stdio","command":"y","enabled":false}"#)
            .unwrap();
    assert!(!off.enabled);
}
