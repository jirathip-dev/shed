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
               extra usage: in use\n";
    assert_eq!(
        c.read_usage(out, now),
        Some(Usage {
            windows: vec![
                window("5h", 100, Some(1_796_101_200)),
                window("7d", 41, Some(1_796_608_799))
            ],
            read_at: now,
            extra: Some(true),
        })
    );
    let quiet = c.read_usage("7d window: 41% used, resets \n", now);
    assert_eq!(
        quiet.map(|u| (u.windows, u.extra)),
        Some((vec![window("7d", 41, None)], Some(false)))
    );
    assert_eq!(c.read_usage("extra usage: in use", now), None);
    assert_eq!(c.read_usage("", now), None);
}

#[test]
fn antigravity_usage_probe_sets_user_agent_and_reads_quota_or_permission_denied() {
    let agy = record("antigravity-acp");
    let probe = agy.usage.as_ref().expect("usage probe");
    assert!(
        probe.command.contains("User-Agent:")
            && probe.command.contains("antigravity/acp/")
            && probe.command.contains("--config -"),
        "{}",
        probe.command
    );
    let now = 1_796_000_000;
    assert_eq!(
        agy.read_usage("quota window: 52% used, resets 2026-12-13T10:33:03Z\n", now),
        Some(Usage {
            windows: vec![Window {
                id: "quota".to_owned(),
                used_pct: 52,
                resets_at: Some(1_797_157_983),
            }],
            read_at: now,
            extra: None,
        })
    );
    assert_eq!(
        agy.read_usage("usage: not read (PERMISSION_DENIED)\n", now),
        None
    );
    assert_eq!(
        agy.read_usage("usage: not exposed (no project in acp_token.json)\n", now),
        None
    );
}
