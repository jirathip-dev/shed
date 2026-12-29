mod fork;
mod form;
mod judge;
mod limit;
mod permission;
mod picks;
mod signed_out;
mod tunnel;
mod usage;
mod watchdog;

use std::collections::BTreeSet;
use std::path::PathBuf;
use std::time::Duration;

use serde_json::{Value, json};
use shed_core::proctree::{self, ProcessTable as _};
use shed_proto::{EventKind, Policy, Provider, Reported};

use super::run::talk;
use super::*;
use crate::fake::fake;
use crate::writer::Out;
use crate::{Lane, turn_idle_timeout};
use shed_proto::Input;
use tokio::io::{AsyncBufReadExt as _, AsyncWriteExt as _, BufReader};
use tokio::sync::mpsc::unbounded_channel;

enum Step {
    Wait(u64),
    Update(Value),
    Ask(&'static str),
    Send(Value),
    EndTurn(&'static str),
    Spawn(shed_core::runner::Input, Vec<String>),
    Kill,
    Next,
}

fn below(pid: i32) -> Vec<i32> {
    let procs = proctree::system().list().unwrap();
    let tree = proctree::tree(&procs, pid, &BTreeSet::new());
    tree.iter().map(|p| p.pid).filter(|&p| p != pid).collect()
}

fn handshake(msg: &Value) -> Option<Value> {
    let result = match msg["method"].as_str()? {
        "initialize" => json!({"protocolVersion": 1,
            "agentCapabilities": {"loadSession": true}, "authMethods": []}),
        "session/new" => json!({"sessionId": "s"}),
        _ => return None,
    };
    Some(json!({"id": msg["id"], "result": result}))
}

async fn scripted(stdio: tokio::io::DuplexStream, mut steps: Vec<Step>, pid: i32) {
    let (read, mut write) = tokio::io::split(stdio);
    let mut lines = BufReader::new(read).lines();
    let mut kept = Vec::new();
    let update = |u: Value| {
        json!({"method": "session/update",
            "params": {"sessionId": "s", "update": u}})
    };
    while let Ok(Some(line)) = lines.next_line().await {
        let msg: Value = serde_json::from_str(&line).unwrap();
        let mut sent = Vec::new();
        if let Some(reply) = handshake(&msg) {
            sent.push(reply);
        } else if msg["method"] != "session/prompt" {
            continue;
        }
        let prompt = msg["method"] == "session/prompt";
        let script = if prompt {
            let turn = steps.iter().position(|s| matches!(s, Step::Next));
            steps.drain(..turn.map_or(steps.len(), |i| i + 1)).collect()
        } else {
            Vec::new()
        };
        for step in script {
            match step {
                Step::Wait(secs) => tokio::time::sleep(Duration::from_secs(secs)).await,
                Step::Update(u) => sent.push(update(u)),
                Step::Ask(title) => sent.push(json!({"id": 99,
                        "method": "session/request_permission", "params": {"sessionId": "s",
                        "toolCall": {"toolCallId": "t", "title": title}, "options": [
                        {"optionId": "ok", "name": "Allow", "kind": "allow_once"}]}})),
                Step::Send(message) => sent.push(message),
                Step::EndTurn(text) => {
                    sent.push(update(json!({"sessionUpdate": "agent_message_chunk",
                            "content": {"type": "text", "text": text}})));
                    sent.push(json!({"id": msg["id"], "result": {"stopReason": "end_turn"}}));
                }
                Step::Spawn(mut input, awaited) => {
                    input.write_all(b"go\n").await.unwrap();
                    let up = |pids: &[i32]| {
                        let commands = proctree::commands(pids);
                        awaited.iter().all(|a| commands.values().any(|c| c == a))
                    };
                    while Some(below(pid)).is_none_or(|p| p.is_empty() || !up(&p)) {
                        tokio::time::sleep(Duration::from_millis(10)).await;
                    }
                    kept.push(input);
                }
                Step::Next => {}
                Step::Kill => {
                    for p in below(pid)
                        .into_iter()
                        .filter_map(rustix::process::Pid::from_raw)
                    {
                        rustix::process::kill_process(p, rustix::process::Signal::KILL).unwrap();
                    }
                }
            }
            for mut m in sent.drain(..) {
                m["jsonrpc"] = json!("2.0");
                write.write_all(format!("{m}\n").as_bytes()).await.unwrap();
            }
        }
        for mut m in sent {
            m["jsonrpc"] = json!("2.0");
            write.write_all(format!("{m}\n").as_bytes()).await.unwrap();
        }
    }
}

type States = Vec<(String, Option<String>)>;

async fn lane(steps: Vec<Step>, pid: Option<i32>, rules: Provider) -> (States, Option<Duration>) {
    let (reports, slept) = reports(steps, pid, rules).await;
    let states = reports.into_iter().map(|r| (r.state, r.note));
    (states.collect(), slept)
}

async fn reports(
    steps: Vec<Step>,
    pid: Option<i32>,
    rules: Provider,
) -> (Vec<Reported>, Option<Duration>) {
    let (bridge, fake) = tokio::io::duplex(1 << 16);
    let (_, err_ours) = tokio::io::duplex(1 << 16);
    tokio::spawn(scripted(fake, steps, pid.unwrap_or(0)));
    let (read, write) = tokio::io::split(bridge);
    let (out, mut outs) = unbounded_channel();
    let (typed, mut inputs) = unbounded_channel();
    typed.send(Input::Prompt("go".to_owned())).unwrap();
    let started = shed_core::clock::tokio_now();
    let mut launch = Launch {
        questions: true,
        ..Launch::default()
    };
    let lane = Box::pin(talk(write, read, err_ours, pid, &mut launch, async |acp| {
        let mut lane = Lane::new(out, Policy::Ask, rules, Duration::from_secs(5));
        lane.drive(acp, &mut inputs, Path::new("/"), Start::default())
            .await
    }));
    let slept = tokio::time::timeout(Duration::from_hours(2), lane).await;
    let slept = matches!(slept, Ok(Ok(true))).then(|| started.elapsed());
    let mut reports = Vec::new();
    while let Ok(o) = outs.try_recv() {
        if let Out::State(r) = o {
            reports.push(r);
        }
    }
    (reports, slept)
}

fn st(state: &str, note: Option<&str>) -> (String, Option<String>) {
    (state.to_owned(), note.map(str::to_owned))
}

enum Beat {
    Thought,
    Stderr,
}

async fn fake_agent(
    stdio: tokio::io::DuplexStream,
    mut stderr: tokio::io::DuplexStream,
    beats: (Beat, u32),
    gap: Duration,
) {
    let (read, mut write) = tokio::io::split(stdio);
    let mut lines = BufReader::new(read).lines();
    let thought = json!({"jsonrpc": "2.0", "method": "session/update", "params": {
            "sessionId": "s", "update": {"sessionUpdate": "agent_thought_chunk",
            "content": {"type": "text", "text": "hm"}}}});
    while let Ok(Some(line)) = lines.next_line().await {
        let msg: Value = serde_json::from_str(&line).unwrap();
        let result = match msg["method"].as_str() {
            Some("initialize") => {
                json!({"protocolVersion": 1, "agentCapabilities": {}, "authMethods": []})
            }
            Some("session/new") => json!({"sessionId": "s"}),
            Some("session/prompt") => {
                for _ in 0..beats.1 {
                    tokio::time::sleep(gap).await;
                    match beats.0 {
                        Beat::Thought => write.write_all(format!("{thought}\n").as_bytes()).await,
                        Beat::Stderr => stderr.write_all(b"still thinking\n").await,
                    }
                    .unwrap();
                }
                tokio::time::sleep(gap).await;
                json!({"stopReason": "end_turn"})
            }
            _ => continue,
        };
        let reply = json!({"jsonrpc": "2.0", "id": msg["id"], "result": result});
        write
            .write_all(format!("{reply}\n").as_bytes())
            .await
            .unwrap();
    }
}
