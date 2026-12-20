use std::os::unix::fs::PermissionsExt as _;

use shed_accounts::{Store, check};
use shed_proto::{AccountAdd, Window};

use super::tests::record;

#[tokio::test]
async fn the_get_usage_probe_fills_the_usage_and_no_data_reads_as_none() {
    let dir = crate::temp_dir("claude-usage");
    let (bin, answer) = (dir.join("bin"), dir.join("answer.jsonl"));
    std::fs::create_dir_all(&bin).expect("bin");
    let fake = bin.join("claude");
    std::fs::write(&fake, "#!/bin/sh\ncat > /dev/null\ncat \"$FAKE_ANSWER\"\n").expect("fake");
    std::fs::set_permissions(&fake, std::fs::Permissions::from_mode(0o755)).expect("mode");
    let mut p = record();
    (p.status, p.credentials) = (Some("echo '{\"loggedIn\": true}'".into()), None);
    let probe = p.usage.as_mut().expect("a usage probe");
    probe.env.insert("PATH".into(), format!("{}:/usr/bin:/bin", bin.display()));
    probe.env.insert("FAKE_ANSWER".into(), answer.display().to_string());
    let store = Store::beside(&dir.join("state.json"));
    let add = AccountAdd { provider: p.agent.clone(), name: "work".into(), ..AccountAdd::default() };
    store.add(&p, &add).expect("added");
    let read = async |text: &str| {
        std::fs::write(&answer, text).expect("answer");
        let account = check::status(&store, &p, "work", "/".as_ref()).await.expect("status");
        account.usage.map(|u| (u.windows, u.extra))
    };
    let window = |id: &str, used_pct, at| Window { id: id.into(), used_pct, resets_at: Some(at) };
    let fixture = include_str!("../../../tests/fixtures/claude-usage.jsonl");
    assert_eq!(read(fixture).await, Some((vec![window("7d", 41, 1_796_608_799)], Some(false))));
    let full = fixture
        .replace(r#""five_hour":null"#, r#""five_hour":{"utilization":100.0,"resets_at":"2026-12-01T05:00:00Z"}"#)
        .replace(r#""is_enabled":false"#, r#""is_enabled":true"#);
    let both = vec![window("5h", 100, 1_796_101_200), window("7d", 41, 1_796_608_799)];
    assert_eq!(read(&full).await, Some((both, Some(true))));
    let scoped = full.replace(
        r#""seven_day_sonnet":null"#,
        r#""seven_day_sonnet":{"utilization":12.6,"resets_at":"2026-12-07T01:59:59+00:00"}"#,
    );
    assert_eq!(
        read(&scoped).await,
        Some((
            vec![
                window("5h", 100, 1_796_101_200),
                window("7d", 41, 1_796_608_799),
                window("7d-sonnet", 13, 1_796_608_799),
            ],
            Some(true),
        ))
    );
    let from_limits = r#"{"type":"control_response","response":{"subtype":"success","request_id":"usage",
        "response":{"rate_limits_available":true,"rate_limits":{"five_hour":null,"seven_day":null,
        "limits":[{"kind":"session","percent":18,"resets_at":"2026-12-01T05:00:00Z","scope":null},
        {"kind":"weekly_all","percent":41,"resets_at":"2026-12-07T01:59:59+00:00","scope":null}],
        "extra_usage":{"is_enabled":false}}}}}"#;
    assert_eq!(
        read(&from_limits.replace('\n', "")).await,
        Some((
            vec![window("5h", 18, 1_796_101_200), window("7d", 41, 1_796_608_799)],
            Some(false),
        ))
    );
    let skipped = r#"{"type":"control_response","response":{"subtype":"success","request_id":"usage",
        "response":{"rate_limits_available":false,"rate_limits":null}}}"#;
    assert_eq!(read(&skipped.replace('\n', "")).await, None);
    assert_eq!(read("").await, None);
}
