use super::*;

#[tokio::test(start_paused = true)]
async fn a_limit_line_is_rate_limited_only_for_an_agent_with_a_pattern() {
    let line = "fake: limit hit, back at 3pm.";
    let (states, slept) = lane(vec![Step::EndTurn(line)], None, fake("fake-acp")).await;
    assert_eq!(
        states,
        [st("working", None), st("rate-limited", Some("3pm"))]
    );
    assert_eq!(slept, None, "a rate-limited lane never hibernates");
    let (states, slept) = lane(vec![Step::EndTurn(line)], None, fake("unknown-acp")).await;
    assert_eq!(states, [st("working", None), st("done", Some("end_turn"))]);
    assert!(slept.is_some());
}

#[tokio::test(start_paused = true)]
async fn a_user_file_changes_the_limit_line_a_lane_reads_without_a_rebuild() {
    let dir = crate::temp_dir("acp-provider");
    let line = "Out of tokens, back at 6pm.";
    let built_in = shed_host::providers::Catalog::built_in();
    let provider = &built_in.iter().next().unwrap().provider;
    let rules = || {
        let catalog = shed_host::providers::Catalog::load(&dir).0;
        catalog.by_id(&provider.id).cloned().unwrap_or_default()
    };
    let (states, _) = lane(vec![Step::EndTurn(line)], None, rules()).await;
    assert_eq!(states, [st("working", None), st("done", Some("end_turn"))]);
    let file = "limit = [\"Out of tokens\"]\nresets = [\"back at \"]\n";
    std::fs::write(dir.join(format!("{}.toml", provider.agent)), file).unwrap();
    let (states, _) = lane(vec![Step::EndTurn(line)], None, rules()).await;
    assert_eq!(
        states,
        [st("working", None), st("rate-limited", Some("6pm"))]
    );
}
