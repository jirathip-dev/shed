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

const LIMIT: &str =
    "You\u{2019}ve reached the cap. Buy more or try again at Dec 28th, 2026 6:47 PM.";

fn capped() -> Provider {
    Provider {
        limit: vec!["reached the cap".to_owned()],
        limit_errors: Some(vec!["capExceeded".to_owned()]),
        resets: vec!["try again at ".to_owned()],
        ..Provider::default()
    }
}

#[tokio::test(start_paused = true)]
async fn bug_961_a_reply_that_quotes_the_limit_message_is_a_normal_reply() {
    let review = "1. `limits.rs:40`: the banner says \"You've reached the cap.\" too early.\n\
        2. No test covers it.\n\nVERDICT: FAIL";
    let (states, _) = lane(vec![Step::EndTurn(review)], None, capped()).await;
    assert_eq!(states, [st("working", None), st("done", Some("end_turn"))]);
}

#[tokio::test(start_paused = true)]
async fn a_reply_that_is_or_ends_with_the_limit_message_is_rate_limited() {
    let half =
        "I read half of it.\n\nYou've reached the cap, try again at Dec 28th, 2026 6:47 PM.\n\n";
    for said in [LIMIT, half] {
        let (states, _) = lane(vec![Step::EndTurn(said)], None, capped()).await;
        let limited = st("rate-limited", Some("Dec 28th, 2026 6:47 PM"));
        assert_eq!(states, [st("working", None), limited], "{said}");
    }
}

#[tokio::test(start_paused = true)]
async fn a_login_failure_in_a_reply_reads_the_rest_of_it_as_a_reply() {
    let rules = Provider {
        auth_errors: vec!["token is stale".to_owned()],
        auth_failures: vec!["Login expired".to_owned()],
        ..capped()
    };
    let quoted =
        "It logs `capExceeded`, \"You've reached the cap.\" or `token is stale`.\nLogin expired";
    let (states, _) = lane(vec![Step::EndTurn(quoted)], None, rules.clone()).await;
    let gone = st("error", Some("auth: Login expired"));
    assert_eq!(states[..2], [st("working", None), gone]);
    let real = "It logs Login expired.\nYou've reached the cap, try again at 3 PM.";
    let (states, _) = lane(vec![Step::EndTurn(real)], None, rules).await;
    let limited = st("rate-limited", Some("3 PM"));
    assert_eq!(states[..2], [st("working", None), limited]);
}
