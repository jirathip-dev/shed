use crate::record;

#[test]
fn antigravity_reads_its_reset_from_its_limit_line() {
    let agy = record("antigravity-acp");
    let line = "Usage Limit Reached\n\nYou have reached your current quota for this period. Your limit will reset in 4 hours.";
    let hit = agy.limit_hit(line).map(|h| h.1);
    assert_eq!(hit, Some(Some("4 hours".to_owned())));
}
