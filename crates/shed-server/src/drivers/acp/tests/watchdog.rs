use super::*;

async fn turn(idle: Duration, beats: (Beat, u32), gap: Duration) -> (Reported, Duration) {
    let (bridge, agent) = tokio::io::duplex(1 << 16);
    let (err_agent, err_ours) = tokio::io::duplex(1 << 16);
    tokio::spawn(fake_agent(agent, err_agent, beats, gap));
    let (read, write) = tokio::io::split(bridge);
    let (out, mut outs) = unbounded_channel();
    let (typed, mut inputs) = unbounded_channel();
    typed.send(Input::Prompt("think hard".to_owned())).unwrap();
    let started = shed_core::clock::tokio_now();
    let mut launch = Launch::default();
    let session = talk(write, read, err_ours, None, &mut launch, async |acp| {
        let mut lane = Lane::new(out, Policy::Ask, Provider::default(), idle);
        lane.drive(acp, &mut inputs, Path::new("/"), Start::default())
            .await
    });
    let ended = async {
        loop {
            match outs.recv().await {
                Some(Out::State(r)) if r.state == "done" || r.state == "error" => return r,
                Some(_) => {}
                None => panic!("the session ended without a state"),
            }
        }
    };
    tokio::select! {
        r = ended => (r, started.elapsed()),
        e = session => panic!("the session ended first: {:?}", e.err()),
    }
}

#[tokio::test(start_paused = true)]
async fn the_default_watchdog_lets_a_turn_think_silently_past_two_minutes() {
    let (r, took) = turn(
        turn_idle_timeout(),
        (Beat::Thought, 0),
        Duration::from_secs(121),
    )
    .await;
    assert_eq!(
        (r.state.as_str(), r.note.as_deref()),
        ("done", Some("end_turn"))
    );
    assert!(took >= Duration::from_secs(121), "took {took:?}");
}

#[tokio::test(start_paused = true)]
async fn thought_chunks_or_stderr_lines_keep_a_turn_alive_past_the_timeout() {
    for beat in [Beat::Thought, Beat::Stderr] {
        let idle = Duration::from_secs(5);
        let (r, took) = turn(idle, (beat, 30), Duration::from_secs(1)).await;
        assert_eq!(
            (r.state.as_str(), r.note.as_deref()),
            ("done", Some("end_turn"))
        );
        assert!(took >= Duration::from_secs(31), "took {took:?}");
    }
}

#[tokio::test(start_paused = true)]
async fn a_silent_turn_ends_as_no_response_after_the_timeout() {
    let idle = Duration::from_secs(5);
    let (r, took) = turn(idle, (Beat::Thought, 0), Duration::from_secs(30)).await;
    assert_eq!(
        (r.state.as_str(), r.note.as_deref()),
        ("error", Some("no response"))
    );
    assert!(
        took >= idle && took < idle + Duration::from_secs(1),
        "took {took:?}"
    );
}

#[tokio::test(start_paused = true)]
async fn a_tool_call_in_progress_runs_past_both_timeouts_then_the_lane_is_done_and_sleeps() {
    let call = |status: &str| {
        json!({"sessionUpdate": "tool_call_update",
            "toolCallId": "t", "title": "cargo test", "status": status})
    };
    let steps = vec![
        Step::Update(call("in_progress")),
        Step::Wait(40),
        Step::EndTurn("still testing"),
        Step::Wait(700),
        Step::Update(call("completed")),
    ];
    let (states, slept) = lane(steps, None, fake("fake-acp")).await;
    let running = st("running", Some("cargo test"));
    let done = st("done", Some("end_turn"));
    assert_eq!(states, [st("working", None), running, done]);
    let slept = slept.expect("it hibernates once done");
    assert!(
        slept >= Duration::from_secs(740 + 600),
        "slept at {slept:?}"
    );
}

#[tokio::test(start_paused = true)]
async fn a_child_left_running_after_the_turn_keeps_the_lane_running_until_it_exits() {
    let script = ["-c", "read _; sleep 900; :"];
    let mut agent = shed_core::runner::piped(
        "sh",
        script,
        Path::new("/"),
        (&[], &std::collections::BTreeMap::new()),
    )
    .unwrap();
    let pid = agent.id().and_then(|p| i32::try_from(p).ok());
    let stdin = agent.stdin.take().unwrap();
    let steps = vec![
        Step::Spawn(stdin),
        Step::EndTurn("started it"),
        Step::Wait(700),
        Step::Kill,
    ];
    let (states, slept) = lane(steps, pid, fake("fake-acp")).await;
    agent.wait().await.unwrap();
    let [working, running, done] = states.as_slice() else {
        panic!("states {states:?}");
    };
    assert_eq!(
        (working, done),
        (&st("working", None), &st("done", Some("end_turn")))
    );
    assert_eq!(running.0, "running");
    let note = running.1.as_deref().unwrap_or("");
    assert!(note.starts_with("running: sleep 900 ("), "note {note:?}");
    let slept = slept.expect("it hibernates once the child is gone");
    assert!(
        slept >= Duration::from_secs(700 + 600),
        "slept at {slept:?}"
    );
}
