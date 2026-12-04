use crate::record;

#[test]
fn the_records_name_their_token_its_variable_and_what_a_run_never_inherits() {
    let c = record("claude");
    assert_eq!(c.scrub, ["CLAUDE_CODE_OAUTH_TOKEN"]);
    assert_eq!(c.token.map(|t| t.days), Some(365));
    let gemini = record("gemini");
    assert_eq!(gemini.token_var.as_deref(), Some("GEMINI_API_KEY"));
    assert!(record("antigravity-acp").token_var.is_none());
}
