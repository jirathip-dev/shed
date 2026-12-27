use crate::record;

#[test]
fn antigravity_reads_its_reset_from_its_limit_line() {
    let agy = record("antigravity-acp");
    let line = "Usage Limit Reached\n\nYou have reached your current quota for this period. Your limit will reset in 4 hours.";
    let hit = agy.limit_hit(line).map(|h| h.1);
    assert_eq!(hit, Some(Some("in 4 hours".to_owned())));
}

#[test]
fn claude_weekly_limit_keeps_the_provider_reset_label() {
    let p = record("claude");
    let line = "Internal error: You've hit your weekly limit · resets Dec 23 at 8am (Asia/Bangkok)";
    assert_eq!(
        p.limit_hit(line).unwrap().1.as_deref(),
        Some("Dec 23 at 8am (Asia/Bangkok)")
    );
}
