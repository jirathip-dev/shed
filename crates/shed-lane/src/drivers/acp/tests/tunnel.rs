use super::*;
use crate::cloud::fake::Looks;
use crate::way::Watched;

const REFUSED: &str = "API Error: Connection refused";

async fn asks_and_fails(
    stdio: tokio::io::DuplexStream,
    asks_first: bool,
    heard: tokio::sync::mpsc::UnboundedSender<Value>,
) {
    let (read, mut write) = tokio::io::split(stdio);
    let mut lines = BufReader::new(read).lines();
    let mut prompts = 0;
    while let Ok(Some(line)) = lines.next_line().await {
        let msg: Value = serde_json::from_str(&line).unwrap();
        let mut sent = Vec::from_iter(handshake(&msg));
        if sent.is_empty() {
            let answer = msg.get("result").cloned();
            heard.send(answer.unwrap_or(msg["method"].clone())).unwrap();
        }
        if msg["method"] == "session/prompt" {
            prompts += 1;
        }
        if msg["method"] == "session/prompt" && prompts == 1 {
            let form = json!({"mode": "form", "sessionId": "s", "message": "Which one?",
                "requestedSchema": {"type": "object", "properties": {}}});
            let approval = json!({"sessionId": "s", "toolCall": {"toolCallId": "t", "title": "rm"},
                "options": [{"optionId": "ok", "name": "Allow", "kind": "allow_once"}]});
            sent = vec![
                json!({"id": 7, "method": "elicitation/create", "params": form}),
                json!({"id": 9, "method": "session/request_permission", "params": approval}),
            ];
            let failed = json!({"id": msg["id"], "error": {"code": -32603, "message": REFUSED}});
            sent.insert(if asks_first { 2 } else { 0 }, failed);
        } else if msg["method"] == "session/prompt" {
            sent = vec![json!({"id": msg["id"], "result": {"stopReason": "end_turn"}})];
        }
        for mut m in sent {
            m["jsonrpc"] = json!("2.0");
            write.write_all(format!("{m}\n").as_bytes()).await.unwrap();
        }
    }
}

async fn suspended(asks_first: bool, cancels: bool) -> (Vec<Value>, Vec<Reported>) {
    let (bridge, agent) = tokio::io::duplex(1 << 16);
    let (_, err_ours) = tokio::io::duplex(1 << 16);
    let (heard, mut answers) = unbounded_channel();
    tokio::spawn(asks_and_fails(agent, asks_first, heard));
    let (read, write) = tokio::io::split(bridge);
    let (out, mut outs) = unbounded_channel();
    let (typed, mut inputs) = unbounded_channel();
    typed.send(Input::Prompt("go".to_owned())).unwrap();
    let mut launch = Launch {
        questions: true,
        ..Launch::default()
    };
    let (way, looks) = Looks::way(Duration::from_mins(3));
    let lane = talk(write, read, err_ours, None, &mut launch, async |acp| {
        let mut lane = Lane::new(out, Policy::Ask, fake("x"), Duration::from_hours(1));
        lane.way = Watched::on(way);
        lane.drive(acp, &mut inputs, Path::new("/"), Start::default())
            .await
    });
    let acts = async {
        shed_core::clock::rest(Duration::from_secs(5)).await;
        looks.broke();
        shed_core::clock::rest(Duration::from_secs(5)).await;
        if cancels {
            typed.send(Input::Cancel).unwrap();
        } else {
            looks.worked(shed_core::clock::tokio_now());
        }
        shed_core::clock::rest(Duration::from_secs(5)).await;
    };
    tokio::select! {
        _ = Box::pin(lane) => panic!("the lane goes on"),
        () = acts => {}
    }
    let answers = std::iter::from_fn(|| answers.try_recv().ok()).collect();
    let reports = std::iter::from_fn(|| outs.try_recv().ok()).filter_map(|out| match out {
        Out::State(r) => Some(r),
        _ => None,
    });
    (answers, reports.collect())
}

fn closed() -> [Value; 2] {
    [
        json!({"action": "cancel"}),
        json!({"outcome": {"outcome": "cancelled"}}),
    ]
}

#[tokio::test(start_paused = true)]
async fn a_cancel_of_a_turn_the_tunnel_suspended_answers_what_the_agent_still_asks() {
    for asks_first in [true, false] {
        let (heard, reports) = suspended(asks_first, true).await;
        assert_eq!(heard[0], "session/prompt");
        assert_eq!(heard.len(), 3, "{heard:?}");
        assert!(closed().iter().all(|c| heard.contains(c)), "{heard:?}");
        let last = reports.last().unwrap();
        let shown = (last.state.as_str(), last.note.as_deref());
        assert_eq!(shown, ("done", Some("cancelled")));
    }
}

#[tokio::test(start_paused = true)]
async fn a_turn_that_goes_on_after_a_break_leaves_nothing_of_the_ended_prompt_open() {
    for asks_first in [true, false] {
        let (heard, reports) = suspended(asks_first, false).await;
        assert_eq!(heard.len(), 4, "{heard:?}");
        let before = &heard[1..3];
        assert!(closed().iter().all(|c| before.contains(c)), "{heard:?}");
        assert_eq!(heard[3], "session/prompt", "the turn goes on");
        let last = reports.last().unwrap();
        let shown = (last.state.as_str(), last.note.as_deref());
        assert_eq!(shown, ("done", Some("end_turn")));
    }
}
