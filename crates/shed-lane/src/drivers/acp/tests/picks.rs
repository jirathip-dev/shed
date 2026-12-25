use super::*;

fn option(category: &str, on: &str) -> Value {
    json!({"id": category, "name": category, "category": category, "type": "select",
        "currentValue": on, "options": [{"value": on, "name": on}]})
}

fn options(rows: &[Value]) -> Vec<SessionConfigOption> {
    serde_json::from_value(json!(rows)).unwrap()
}

fn picks(launch: &Launch) -> (Option<&str>, Option<&str>, Option<&str>) {
    let env = launch.picks.first().map(|(_, value)| value.as_str());
    let (model, effort) = (&launch.session_model, &launch.session_effort);
    (env, model.as_deref(), effort.as_deref())
}

#[test]
fn a_confirmed_model_is_kept_where_the_pick_was_and_takes_its_own_effort() {
    let with = |env: bool, effort: Option<&str>| Launch {
        picks: Vec::from_iter(env.then(|| ("MODEL".to_owned(), "smart".to_owned()))),
        session_model: (!env).then(|| "smart".to_owned()),
        session_effort: effort.map(str::to_owned),
        ..Launch::default()
    };
    let bare = options(&[option("model", "plain")]);
    let both = options(&[option("model", "wise"), option("thought_level", "low")]);
    for (env, effort, told, left) in [
        (true, Some("high"), &bare, (Some("plain"), None, None)),
        (false, Some("high"), &bare, (None, Some("plain"), None)),
        (true, Some("high"), &both, (Some("wise"), None, Some("low"))),
        (false, None, &both, (None, Some("wise"), None)),
    ] {
        let mut launch = with(env, effort);
        launch.confirmed(&Category::Model, told);
        assert_eq!(picks(&launch), left);
    }
    let mut launch = with(true, None);
    launch.confirmed(&Category::ThoughtLevel, &both);
    assert_eq!(picks(&launch), (Some("smart"), None, Some("low")));
}

fn offer(on: &str) -> Value {
    let all = ["default", "medium", "high"].map(|v| json!({"value": v, "name": v}));
    let mut option = option("thought_level", on);
    option["options"] = json!(all);
    json!([option])
}

fn config(on: &str) -> Value {
    json!({"sessionUpdate": "config_option_update", "configOptions": offer(on)})
}

struct Told {
    update: Value,
    before: &'static [&'static str],
    refuses: bool,
}

async fn telling(io: tokio::io::DuplexStream, told: Told) {
    let (read, mut write) = tokio::io::split(io);
    let mut lines = BufReader::new(read).lines();
    let modes = json!({"currentModeId": "ask", "availableModes": [
        {"id": "ask", "name": "Ask"}, {"id": "plan", "name": "Plan"}]});
    let update = json!({"jsonrpc": "2.0", "method": "session/update",
        "params": {"sessionId": "s", "update": told.update}});
    while let Ok(Some(line)) = lines.next_line().await {
        let msg: Value = serde_json::from_str(&line).unwrap();
        let method = msg["method"].as_str().unwrap_or_default();
        let mut reply = json!({"jsonrpc": "2.0", "id": msg["id"]});
        match method {
            "initialize" => {
                reply["result"] = json!({"protocolVersion": 1, "authMethods": [],
                    "agentCapabilities": {"loadSession": true, "sessionCapabilities": {"fork": {}}}});
            }
            "session/set_config_option" if told.refuses => {
                reply["error"] = json!({"code": -32602, "message": "not now"});
            }
            "session/set_config_option" => {
                assert_eq!(msg["params"]["value"], "high");
                reply["result"] = json!({"configOptions": offer("high")});
            }
            _ => {
                reply["result"] =
                    json!({"sessionId": "s", "configOptions": offer("default"), "modes": modes});
            }
        }
        let first = told.before.contains(&method).then(|| format!("{update}\n"));
        let sent = format!("{}{reply}\n", first.unwrap_or_default());
        write.write_all(sent.as_bytes()).await.unwrap();
    }
}

fn high() -> Launch {
    Launch {
        session_effort: Some("high".to_owned()),
        effort_in_args: true,
        ..Launch::default()
    }
}

async fn opened(launch: &mut Launch, resumed: bool, told: Told) -> Vec<Heard> {
    let start = Start {
        session: "s".to_owned(),
        resumed,
        deliver: None,
    };
    let (bridge, agent) = tokio::io::duplex(65536);
    let (_err, stderr) = tokio::io::duplex(16);
    tokio::spawn(telling(agent, told));
    let (read, write) = tokio::io::split(bridge);
    let heard = talk(write, read, stderr, None, launch, async |acp| {
        acp.open(Path::new("/"), &start).await?;
        while let Ok(m) = acp.from.try_recv() {
            let held = acp.hear(m);
            acp.notes.extend(held);
        }
        Ok(Vec::from(std::mem::take(&mut acp.notes)))
    });
    heard.await.unwrap()
}

fn efforts<'h>(heard: &'h [Heard]) -> Vec<&'h str> {
    let effort = |h: &'h Heard| match h {
        Heard::Effort(e) => Some(e.as_str()),
        _ => None,
    };
    heard.iter().filter_map(effort).collect()
}

fn lines<'h>(heard: &'h [Heard]) -> Vec<&'h str> {
    let line = |h: &'h Heard| match h {
        Heard::Note(line) => Some(line.as_str()),
        _ => None,
    };
    heard.iter().filter_map(line).collect()
}

#[tokio::test]
async fn an_update_older_than_the_answer_to_a_pick_does_not_undo_it() {
    for (resumed, opens) in [
        (false, &["session/new", "session/set_config_option"]),
        (true, &["session/load", "session/set_config_option"]),
    ] {
        let mut launch = high();
        let told = Told {
            update: config("default"),
            before: opens,
            refuses: false,
        };
        let heard = opened(&mut launch, resumed, told).await;
        assert_eq!(efforts(&heard), ["high"], "resumed: {resumed}");
        assert_eq!(picks(&launch), (None, None, Some("high")));
    }
}

#[tokio::test]
async fn a_mode_told_while_a_pick_is_set_is_newer_than_the_one_the_session_opened_in() {
    for (resumed, fork) in [(false, None), (true, None), (false, Some("parent"))] {
        let mut launch = Launch {
            fork: fork.map(str::to_owned),
            ..high()
        };
        let told = Told {
            update: json!({"sessionUpdate": "current_mode_update", "currentModeId": "plan"}),
            before: &["session/set_config_option"],
            refuses: false,
        };
        let heard = opened(&mut launch, resumed, told).await;
        let mode = |h: &Heard| match h {
            Heard::Mode(mode) | Heard::Modes { mode, .. } => Some(mode.clone()),
            _ => None,
        };
        let modes: Vec<_> = heard.iter().filter_map(mode).collect();
        assert_eq!(modes, ["ask", "plan"], "resumed: {resumed}, fork: {fork:?}");
    }
}

#[tokio::test]
async fn a_refused_effort_gives_way_to_the_one_the_agent_told_last_and_is_not_tried_again() {
    let refuses = |update: &str, before| Told {
        update: config(update),
        before,
        refuses: true,
    };
    let why = "shed: the session goes on without its effort pick: agent refused effort: ";
    for resumed in [false, true] {
        let mut launch = high();
        let told = refuses("medium", &["session/set_config_option"]);
        let heard = opened(&mut launch, resumed, told).await;
        assert_eq!(efforts(&heard), ["medium"], "resumed: {resumed}");
        let said = lines(&heard);
        assert!(
            matches!(said[..], [line] if line.starts_with(why)),
            "{said:?}"
        );
        assert_eq!(picks(&launch), (None, None, Some("medium")));

        let mut launch = high();
        let heard = opened(&mut launch, resumed, refuses("medium", &[])).await;
        assert_eq!(efforts(&heard), ["default"], "resumed: {resumed}");
        assert_eq!(picks(&launch), (None, None, Some("default")));
        let heard = opened(&mut launch, true, refuses("medium", &[])).await;
        assert_eq!(lines(&heard), [""; 0]);
    }
}

#[test]
fn a_refused_model_is_not_kept_and_leaves_the_effort() {
    let mut launch = Launch {
        session_model: Some("smart".to_owned()),
        ..high()
    };
    let reads = options(&[option("model", "plain"), option("thought_level", "low")]);
    launch.refused(&Category::Model, &reads);
    assert_eq!(picks(&launch), (None, Some("plain"), Some("high")));
}
