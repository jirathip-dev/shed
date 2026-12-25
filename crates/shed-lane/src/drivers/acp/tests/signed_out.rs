use super::*;

const LINE: &str = "fake: login gone";

async fn failing(io: tokio::io::DuplexStream, at: &'static str, error: Value) {
    let (read, mut write) = tokio::io::split(io);
    let mut lines = BufReader::new(read).lines();
    while let Ok(Some(line)) = lines.next_line().await {
        let msg: Value = serde_json::from_str(&line).unwrap();
        let mut reply = json!({"jsonrpc": "2.0", "id": msg["id"]});
        if msg["method"] == at {
            reply["error"] = error.clone();
        } else if let Some(known) = handshake(&msg) {
            reply["result"] = known["result"].clone();
        } else {
            continue;
        }
        write
            .write_all(format!("{reply}\n").as_bytes())
            .await
            .unwrap();
    }
}

async fn fails(at: &'static str, error: Value, rules: Provider) -> (String, Vec<String>) {
    let (bridge, agent) = tokio::io::duplex(1 << 16);
    let (_err, stderr) = tokio::io::duplex(16);
    tokio::spawn(failing(agent, at, error));
    let (read, write) = tokio::io::split(bridge);
    let (out, mut outs) = unbounded_channel();
    let (typed, mut inputs) = unbounded_channel();
    typed.send(Input::Prompt("go".to_owned())).unwrap();
    let mut launch = Launch::default();
    let start = Start {
        session: "s".to_owned(),
        resumed: at == "session/load",
        deliver: None,
    };
    let lane = Box::pin(talk(write, read, stderr, None, &mut launch, async |acp| {
        let mut lane = Lane::new(out, Policy::Ask, rules, Duration::from_secs(5));
        lane.drive(acp, &mut inputs, Path::new("/"), start).await
    }));
    let ended = tokio::time::timeout(Duration::from_mins(1), lane).await;
    let mut note = match ended {
        Ok(Err(e)) => e.to_string(),
        _ => String::new(),
    };
    let mut stops = Vec::new();
    while let Ok(o) = outs.try_recv() {
        match o {
            Out::State(r) if r.state == "error" => note = r.note.unwrap_or_default(),
            Out::Emit(EventKind::Reply { stop_reason, .. }) => stops.push(stop_reason),
            _ => {}
        }
    }
    (note, stops)
}

const STARTS: [&str; 2] = ["session/new", "session/load"];

#[tokio::test(start_paused = true)]
async fn the_standard_login_error_is_an_auth_note_with_and_without_auth_failures() {
    for id in ["fake-acp", "unknown-acp"] {
        for said in [
            "Authentication required",
            "Authentication required.",
            "Authentication required: 401: the key is invalid",
        ] {
            let error = json!({"code": -32000, "message": said, "data": {"reason": "x"}});
            let want = format!("auth: {said}");
            let (note, stops) = fails("session/prompt", error.clone(), fake(id)).await;
            assert_eq!((note, stops), (want.clone(), vec!["auth_error".to_owned()]));
            for at in STARTS {
                let (note, _) = fails(at, error.clone(), fake(id)).await;
                assert_eq!(note, want, "{id} {at}");
            }
        }
    }
}

#[tokio::test(start_paused = true)]
async fn the_code_or_the_message_alone_is_a_plain_error() {
    for (code, said) in [
        (-32000, "keychain"),
        (-32603, "Authentication required"),
        (-32000, "Authentication required for MCP Server: 'notes.'"),
        (-32000, "MCP OAuth refresh token was rejected"),
    ] {
        let error = json!({"code": code, "message": said});
        for id in ["fake-acp", "unknown-acp"] {
            let (note, stops) = fails("session/prompt", error.clone(), fake(id)).await;
            assert_eq!((note.as_str(), stops), (said, Vec::new()), "{id}");
            for at in STARTS {
                let (note, _) = fails(at, error.clone(), fake(id)).await;
                assert_eq!(note, format!("acp: agent refused: {said}"), "{id} {at}");
            }
        }
    }
}

#[tokio::test(start_paused = true)]
async fn a_record_s_line_is_found_in_the_message_and_in_the_data() {
    for error in [
        json!({"code": -32603, "message": LINE}),
        json!({"code": -32603, "message": "Internal error", "data": format!("{LINE}\n\nagain")}),
        json!({"code": -32603, "message": "Internal error", "data": {"details": LINE}}),
    ] {
        for at in ["session/prompt", "session/new", "session/load"] {
            let (note, _) = fails(at, error.clone(), fake("fake-acp")).await;
            assert!(note.starts_with("auth: ") && note.contains(LINE), "{note}");
            let (note, _) = fails(at, error.clone(), fake("unknown-acp")).await;
            assert!(!note.is_empty() && !note.starts_with("auth: "), "{note}");
        }
    }
}

#[tokio::test(start_paused = true)]
async fn a_built_in_error_line_counts_in_an_error_and_not_in_a_reply_that_quotes_it() {
    let catalog = crate::Catalog::built_in();
    let mut seen = 0;
    for rules in catalog.iter().map(|e| &e.provider) {
        for line in &rules.auth_errors {
            seen += 1;
            let error = json!({"code": -32603, "message": format!("Internal error: {line}")});
            for at in ["session/prompt", "session/new", "session/load"] {
                let (note, _) = fails(at, error.clone(), rules.clone()).await;
                assert!(note.starts_with("auth: ") && note.contains(line), "{note}");
            }
            let quoted = json!({"sessionUpdate": "agent_message_chunk",
                "content": {"type": "text", "text": format!("The log says:\n{line}\n")}});
            let steps = vec![Step::Update(quoted), Step::EndTurn("so rotate the key.")];
            let (states, _) = lane(steps, None, rules.clone()).await;
            let ended: Vec<_> = states.iter().map(|(s, _)| s.as_str()).collect();
            assert!(
                ended.contains(&"done") && !ended.contains(&"error"),
                "{states:?}"
            );
        }
    }
    assert!(seen > 0, "no built-in record has an error line");
}
