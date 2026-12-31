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

#[derive(serde::Deserialize)]
struct Seed781 {
    helper: String,
    job: String,
    job_note: String,
}

fn seed_781() -> Seed781 {
    toml::from_str(include_str!(
        "../../../../../shed-server/tests/seeds/bug-781.toml"
    ))
    .unwrap()
}

fn sh_agent(
    script: &str,
) -> (
    shed_core::runner::Piped,
    Option<i32>,
    shed_core::runner::Input,
) {
    let mut agent = shed_core::runner::piped(
        "sh",
        ["-c", script],
        Path::new("/"),
        (&[], &std::collections::BTreeMap::new()),
    )
    .unwrap();
    let pid = agent.id().and_then(|p| i32::try_from(p).ok());
    let stdin = agent.stdin.take().unwrap();
    (agent, pid, stdin)
}

#[tokio::test(start_paused = true)]
async fn a_child_left_running_after_the_turn_keeps_the_lane_running_until_it_exits() {
    let seed = seed_781();
    let (mut agent, pid, stdin) = sh_agent(&seed.job);
    let mut rules = fake("fake-acp");
    rules.cache = Some(shed_proto::Cache {
        plan: 60,
        api: 60,
        api_vars: Vec::new(),
    });
    let job = seed.job_note.strip_prefix("running: ");
    let job = job.and_then(|j| j.strip_suffix(" (")).unwrap();
    let steps = vec![
        Step::Spawn(stdin, vec![job.to_owned()]),
        Step::EndTurn("started it"),
        Step::Wait(70),
        Step::Kill,
    ];
    let (states, slept) = lane(steps, pid, rules).await;
    agent.wait().await.unwrap();
    let [working, running @ .., done] = states.as_slice() else {
        panic!("states {states:?}");
    };
    assert_eq!(
        (working, done),
        (&st("working", None), &st("done", Some("end_turn")))
    );
    let of_the_job = |(state, note): &(String, Option<String>)| {
        state == "running" && note.as_ref().is_some_and(|n| n.starts_with(&seed.job_note))
    };
    assert!(
        !running.is_empty() && running.iter().all(of_the_job),
        "states {states:?}"
    );
    let slept = slept.expect("it hibernates once the child is gone");
    assert!(slept >= Duration::from_secs(70 + 60), "slept at {slept:?}");
}

#[tokio::test(start_paused = true)]
async fn a_copy_of_the_agent_left_after_the_turn_lets_the_lane_be_done_until_the_next_prompt() {
    let (mut agent, pid, stdin) = sh_agent(&seed_781().helper);
    let steps = vec![
        Step::Spawn(stdin, Vec::new()),
        Step::EndTurn("started"),
        Step::Next,
        Step::Kill,
        Step::EndTurn("again"),
    ];
    let (bridge, fake_link) = tokio::io::duplex(1 << 16);
    let (_, err_ours) = tokio::io::duplex(1 << 16);
    tokio::spawn(scripted(fake_link, steps, pid.unwrap_or(0)));
    let (read, write) = tokio::io::split(bridge);
    let (out, mut outs) = unbounded_channel();
    let (typed, mut inputs) = unbounded_channel();
    typed.send(Input::Prompt("go".to_owned())).unwrap();
    let mut launch = Launch::default();
    let session = talk(write, read, err_ours, pid, &mut launch, async |acp| {
        let mut lane = Lane::new(out, Policy::Ask, fake("fake-acp"), Duration::from_secs(5));
        lane.drive(acp, &mut inputs, Path::new("/"), Start::default())
            .await
    });
    let mut states = Vec::new();
    let watch = async {
        while let Some(o) = outs.recv().await {
            let Out::State(r) = o else { continue };
            states.push((r.state, r.note));
            let done = states.iter().filter(|s| s.0 == "done").count();
            if done == 1 && states.last().is_some_and(|s| s.0 == "done") {
                typed.send(Input::Prompt("again".to_owned())).unwrap();
            }
            if done == 2 {
                return;
            }
        }
    };
    let run = async {
        tokio::select! {
            () = watch => {}
            e = session => panic!("the session ended first: {:?}", e.err()),
        }
    };
    let ended = tokio::time::timeout(Duration::from_mins(1), run).await;
    agent.wait().await.unwrap();
    let (working, done) = (st("working", None), st("done", Some("end_turn")));
    assert_eq!(states, [working.clone(), done.clone(), working, done]);
    assert!(ended.is_ok(), "the second turn never ended");
}

#[derive(serde::Deserialize)]
struct Seed894 {
    script: String,
    helper: String,
    below_helper: String,
    job: String,
}

#[tokio::test(start_paused = true)]
async fn bug_894_every_child_left_running_is_reported_with_its_whole_command() {
    let seed: Seed894 = toml::from_str(include_str!(
        "../../../../../shed-server/tests/seeds/bug-894.toml"
    ))
    .unwrap();
    let (mut agent, pid, stdin) = sh_agent(&seed.script);
    let steps = vec![
        Step::Spawn(stdin, vec![seed.below_helper.clone(), seed.job.clone()]),
        Step::EndTurn("started them"),
        Step::Wait(20),
        Step::Kill,
    ];
    let (reports, _) = reports(steps, pid, fake("fake-acp")).await;
    agent.wait().await.unwrap();
    let [working, running, .., done] = reports.as_slice() else {
        panic!("reports {reports:?}");
    };
    assert_eq!(
        (working.state.as_str(), done.state.as_str()),
        ("working", "done")
    );
    assert!(working.children.is_empty() && done.children.is_empty());
    assert_eq!(running.state, "running");
    let find = |command: &str| {
        let found = running.children.iter().find(|c| c.command == command);
        found.unwrap_or_else(|| panic!("no {command:?} in {running:?}"))
    };
    let (helper, below, job) = (
        find(&seed.helper),
        find(&seed.below_helper),
        find(&seed.job),
    );
    assert_eq!(running.children.len(), 3, "{running:?}");
    assert!(seed.helper.find(&seed.below_helper) > Some(60));
    assert_eq!((helper.ppid, below.ppid), (pid.unwrap(), helper.pid));
    assert_eq!(job.ppid, pid.unwrap());
    let note = running.note.as_deref().unwrap();
    assert!(note.ends_with("m) +1 more"), "{note}");
    assert!(note.chars().count() < 90, "{note}");
}
