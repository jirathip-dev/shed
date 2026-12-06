use crate::record;

#[test]
fn the_records_name_their_login_and_antigravity_has_no_logout() {
    assert_eq!(record("claude").login.as_deref(), Some("claude auth login"));
    assert_eq!(record("gemini").login.as_deref(), Some("gemini"));
    assert!(record("antigravity-acp").logout.is_none());
}
