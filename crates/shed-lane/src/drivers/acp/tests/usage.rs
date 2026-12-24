use super::*;
use shed_proto::{AcpUsage, Tokens};

async fn prompt_script(stdio: tokio::io::DuplexStream, turns: Vec<(Option<Value>, Value)>) {
    let (read, mut write) = tokio::io::split(stdio);
    let mut lines = BufReader::new(read).lines();
    let mut turns = turns.into_iter();
    while let Ok(Some(line)) = lines.next_line().await {
        let msg: Value = serde_json::from_str(&line).unwrap();
        let mut sent = Vec::new();
        if let Some(reply) = handshake(&msg) {
            sent.push(reply);
        } else if msg["method"] == "session/prompt" {
            let Some((update, result)) = turns.next() else {
                break;
            };
            if let Some(u) = update {
                sent.push(json!({
                    "method": "session/update",
                    "params": {"sessionId": "s", "update": u}
                }));
            }
            sent.push(json!({"id": msg["id"], "result": result}));
        } else {
            continue;
        }
        for mut m in sent {
            m["jsonrpc"] = json!("2.0");
            write.write_all(format!("{m}\n").as_bytes()).await.unwrap();
        }
    }
}

async fn run_turns(turns: Vec<(Option<Value>, Value)>) -> Vec<AcpUsage> {
    let (bridge, fake) = tokio::io::duplex(1 << 16);
    let (_, err_ours) = tokio::io::duplex(1 << 16);
    let count = turns.len();
    tokio::spawn(prompt_script(fake, turns));
    let (read, write) = tokio::io::split(bridge);
    let (out, mut outs) = unbounded_channel();
    let (typed, mut inputs) = unbounded_channel();
    for i in 0..count {
        typed.send(Input::Prompt(format!("p{i}"))).unwrap();
    }
    let mut launch = Launch::default();
    let done = tokio::time::timeout(
        Duration::from_hours(2),
        Box::pin(talk(
            write,
            read,
            err_ours,
            None,
            &mut launch,
            async |acp| {
                let mut lane = Lane::new(
                    out,
                    Policy::Ask,
                    Provider::default(),
                    Duration::from_secs(5),
                );
                lane.drive(acp, &mut inputs, Path::new("/"), Start::default())
                    .await
            },
        )),
    )
    .await;
    drop(typed);
    assert!(matches!(done, Ok(Ok(true))), "{done:?}");
    let mut seen = Vec::new();
    while let Ok(o) = outs.try_recv() {
        if let Out::Emit(EventKind::Usage(u)) = o {
            seen.push(u);
        }
    }
    seen
}

#[tokio::test(start_paused = true)]
async fn prompt_response_usage_populates_turn_and_total_tokens_with_or_without_usage_update() {
    let ctx = json!({"sessionUpdate": "usage_update", "used": 50_000, "size": 1_048_576});
    let r1 = json!({
        "stopReason": "end_turn",
        "usage": {
            "totalTokens": 50_000,
            "inputTokens": 1_200,
            "cachedReadTokens": 48_000,
            "cachedWriteTokens": 0,
            "outputTokens": 800,
            "thoughtTokens": 200
        }
    });
    let r2 = json!({
        "stopReason": "end_turn",
        "usage": {
            "totalTokens": 1_000,
            "inputTokens": 300,
            "cachedReadTokens": 500,
            "cachedWriteTokens": 100,
            "outputTokens": 100
        }
    });
    let seen = run_turns(vec![(Some(ctx), r1), (None, r2)]).await;
    let t1 = Tokens {
        input: 1_200,
        cache_read: 48_000,
        cache_write: 0,
        output: 800,
    };
    let t2 = Tokens {
        input: 300,
        cache_read: 500,
        cache_write: 100,
        output: 100,
    };
    assert_eq!(
        seen,
        vec![
            AcpUsage {
                used: Some(50_000),
                size: Some(1_048_576),
                cost: None,
                turn: None,
                total: None,
            },
            AcpUsage {
                used: Some(50_000),
                size: Some(1_048_576),
                cost: None,
                turn: Some(t1),
                total: Some(t1),
            },
            AcpUsage {
                used: Some(50_000),
                size: Some(1_048_576),
                cost: None,
                turn: Some(t2),
                total: Some(t1.plus(t2)),
            },
        ]
    );

    let solo = json!({
        "stopReason": "end_turn",
        "usage": {"totalTokens": 150, "inputTokens": 100, "outputTokens": 50}
    });
    let without_ctx = run_turns(vec![(None, solo)]).await;
    let t = Tokens {
        input: 100,
        cache_read: 0,
        cache_write: 0,
        output: 50,
    };
    assert_eq!(
        without_ctx,
        vec![AcpUsage {
            used: None,
            size: None,
            cost: None,
            turn: Some(t),
            total: Some(t),
        }]
    );
}

proptest::proptest! {
    #[test]
    fn prop_a_cache_share_is_the_exact_floor_percentage(
        counts in proptest::array::uniform4(proptest::prop_oneof![0..200_u64, proptest::num::u64::ANY]),
    ) {
        let [input, cache_read, cache_write, output] = counts;
        let tokens = Tokens { input, cache_read, cache_write, output };
        let all: u128 = [input, cache_read, cache_write].map(u128::from).iter().sum();
        let exact = (u128::from(cache_read) * 100).checked_div(all);
        proptest::prop_assert_eq!(tokens.cache_share().map(u128::from), exact);
    }
}
