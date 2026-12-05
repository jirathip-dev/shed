use super::*;

#[tokio::test(start_paused = true)]
async fn a_permission_request_waits_for_approval_and_never_times_out() {
    let call = json!({"sessionUpdate": "tool_call", "toolCallId": "t", "title": "rm notes",
            "status": "pending"});
    let (states, slept) = lane(
        vec![Step::Update(call), Step::Ask("rm notes")],
        None,
        fake("x"),
    )
    .await;
    let waiting = st("waiting-approval", Some("rm notes"));
    assert_eq!(
        states,
        [
            st("working", None),
            st("running", Some("rm notes")),
            waiting
        ]
    );
    assert_eq!(slept, None);
}
