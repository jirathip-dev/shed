use serde_json::Value;
use shed_proto::{ErrorCode, Hello, OLDEST_PROTOCOL, PROTOCOL, RpcError, Tool, build};

fn peer(protocol: u32, oldest: Option<u32>) -> Hello {
    Hello {
        build: "abc1234".into(),
        protocol,
        oldest,
        ..Hello::ours()
    }
}

#[test]
fn bug_767_hello_window_boundaries() {
    assert!(peer(PROTOCOL, Some(PROTOCOL)).compatible());
    assert!(peer(OLDEST_PROTOCOL, None).compatible());
    assert!(!peer(OLDEST_PROTOCOL - 1, None).compatible());
    assert!(!peer(PROTOCOL + 1, Some(PROTOCOL + 1)).compatible());
    assert!(peer(PROTOCOL + 1, Some(PROTOCOL)).compatible());
    assert!(!peer(PROTOCOL + 1, None).compatible());
    let other = Hello {
        product: "other".into(),
        ..Hello::ours()
    };
    assert!(!other.compatible());
    assert_eq!(Hello::answer(&peer(PROTOCOL, None)), Hello::ours());
    assert_eq!(Hello::answer(&peer(PROTOCOL + 1, None)), Hello::ours());
    let older = Hello::answer(&peer(PROTOCOL - 1, Some(OLDEST_PROTOCOL)));
    assert_eq!((older.protocol, older.oldest), (PROTOCOL - 1, None));
    assert_eq!(older.build, build());
}

#[test]
fn a_version_refusal_names_the_side_to_update() {
    let server = peer(PROTOCOL, Some(5));
    let at_oldest = RpcError::version(&peer(5, None), &server);
    assert_eq!(at_oldest.code, ErrorCode::Version.code());
    assert_eq!(
        at_oldest.message,
        format!(
            "SHED_VERSION: client abc1234 protocol 5-5 / server abc1234 protocol 5-{PROTOCOL}; update the server and restart shed serve"
        )
    );
    let below = RpcError::version(&peer(4, Some(2)), &server);
    assert!(
        below.message.contains("protocol 2-4 /"),
        "{}",
        below.message
    );
    assert!(
        below.message.ends_with("; update the client"),
        "{}",
        below.message
    );
    assert_eq!(below.to_string(), below.message);
}

#[test]
fn an_error_carries_its_data() {
    let err = RpcError::new(ErrorCode::NameTaken, "x").with_data(Value::from(7));
    assert_eq!(err.message, "NAME_TAKEN: x");
    assert_eq!(err.data.as_deref(), Some(&Value::from(7)));
}

#[test]
fn source_and_label_fall_back_in_order() {
    let tool = Tool {
        name: "orch".into(),
        exe: "/bin/orch".into(),
    };
    let mut hello = Hello {
        client: Some("drover".into()),
        tool: Some(tool),
        ..Hello::ours()
    };
    assert_eq!(hello.source(), "drover");
    hello.client = Some(String::new());
    assert_eq!(hello.source(), "orch");
    hello.tool = None;
    assert_eq!(hello.source(), "unknown");
    let mut label = peer(PROTOCOL, None);
    assert_eq!(label.label(), "abc1234");
    label.product = "other".into();
    assert_eq!(label.label(), "other abc1234");
    label.product = String::new();
    label.build = String::new();
    assert_eq!(label.label(), "unnamed unknown");
}
