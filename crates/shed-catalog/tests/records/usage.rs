use shed_proto::{Usage, Window};

use crate::record;

#[test]
fn claude_usage_from_its_probe_lines() {
    let c = record("claude");
    let now = 1_796_000_000;
    let window = |id: &str, used_pct, resets_at| Window {
        id: id.to_owned(),
        used_pct,
        resets_at,
    };
    let out = "5h window: 100% used, resets 2026-12-01T05:00:00Z\n\
               7d window: 41% used, resets 2026-12-07T01:59:59.719819+00:00\n\
               7d-sonnet window: 15% used, resets 2026-12-07T01:59:59+00:00\n\
               extra usage: in use\n";
    let parsed = c.read_usage(out, now);
    assert_eq!(
        parsed,
        Some(Usage {
            windows: vec![
                window("5h", 100, Some(1_796_101_200)),
                window("7d", 41, Some(1_796_608_799)),
                window("7d-sonnet", 15, Some(1_796_608_799)),
            ],
            read_at: now,
            extra: Some(true),
        })
    );
    let json = serde_json::to_value(&parsed).expect("serialize usage");
    assert_eq!(json["windows"][0]["id"], "5h");
    assert_eq!(json["windows"][1]["id"], "7d");
    assert_eq!(json["windows"][2]["id"], "7d-sonnet");
    let quiet = c.read_usage("7d window: 41% used, resets \n", now);
    assert_eq!(
        quiet.map(|u| (u.windows, u.extra)),
        Some((vec![window("7d", 41, None)], Some(false)))
    );
    assert_eq!(c.read_usage("extra usage: in use", now), None);
    assert_eq!(c.read_usage("", now), None);
}

#[test]
fn antigravity_usage_probe_sets_user_agent_and_reads_5h_and_7d_windows_or_errors() {
    let agy = record("antigravity-acp");
    let probe = agy.usage.as_ref().expect("usage probe");
    assert!(
        probe.command.contains("User-Agent:")
            && probe.command.contains("antigravity/acp/")
            && probe
                .command
                .contains("v1internal:retrieveUserQuotaSummary")
            && probe.command.contains("--config -"),
        "{}",
        probe.command
    );
    let now = 1_796_000_000;
    let out = "5h window: 21% used, resets 2026-12-13T10:33:03Z\n\
               7d window: 52% used, resets 2026-12-19T10:33:03Z\n";
    let parsed = agy.read_usage(out, now);
    assert_eq!(
        parsed,
        Some(Usage {
            windows: vec![
                Window {
                    id: "5h".to_owned(),
                    used_pct: 21,
                    resets_at: Some(1_797_157_983),
                },
                Window {
                    id: "7d".to_owned(),
                    used_pct: 52,
                    resets_at: Some(1_797_676_383),
                },
            ],
            read_at: now,
            extra: None,
        })
    );
    let json = serde_json::to_value(&parsed).expect("serialize usage");
    assert_eq!(json["windows"][0]["id"], "5h");
    assert_eq!(json["windows"][0]["used_pct"], 21);
    assert_eq!(json["windows"][1]["id"], "7d");
    assert_eq!(json["windows"][1]["used_pct"], 52);
    assert_eq!(
        agy.read_usage("usage: not read (PERMISSION_DENIED)\n", now),
        None
    );
    assert_eq!(
        agy.read_usage("usage: not exposed (no project in acp_token.json)\n", now),
        None
    );
}

#[test]
fn codex_usage_reads_5h_and_7d_in_canonical_order() {
    let codex = record("codex");
    let now = 1_796_000_000;
    let out = "7d window: 4% used, resets 1798100000\n\
               5h window: 83% used, resets 1798015615\n";
    assert_eq!(
        codex.read_usage(out, now),
        Some(Usage {
            windows: vec![
                Window {
                    id: "5h".to_owned(),
                    used_pct: 83,
                    resets_at: Some(1_798_015_615),
                },
                Window {
                    id: "7d".to_owned(),
                    used_pct: 4,
                    resets_at: Some(1_798_100_000),
                },
            ],
            read_at: now,
            extra: None,
        })
    );
}
