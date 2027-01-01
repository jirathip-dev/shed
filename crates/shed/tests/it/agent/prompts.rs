use std::io::{BufRead as _, BufReader, Read as _, Write as _};
use std::net::TcpStream;
use std::path::Path;
use std::process::Stdio;
use std::time::Duration;

use serde_json::{Value, json};
use shed_host::{clock, runner};

use super::{Agent, Go};
use crate::common::eventually;
use crate::spawn::Program;

pub(super) fn run(agent: &mut Agent, text: &str) -> Go<Value> {
    let word = text.split(' ').next().unwrap_or_default();
    let run = match word {
        "account" => account,
        "args" => args,
        "ask" => ask,
        "auth" => auth,
        "blocks" => blocks,
        "busy" => busy,
        "by" => by,
        "commands" => commands,
        "effort" => effort,
        "env" => env,
        "join" => join,
        "limit" => limit,
        "mcp" => mcp,
        "mode" => mode,
        "pair" => pair,
        "proxy" => proxy,
        "quota" => quota,
        "replay" => replay,
        "silent" => silent,
        "slow" => slow,
        "tokens" => |_: &mut Agent, _: &str| Ok(counted()),
        "tool" => tool,
        "unauth" => |_: &mut Agent, _: &str| {
            Ok(json!({"error": {"code": -32000, "message": "Authentication required"}}))
        },
        "unknown" => unknown,
        "usage" => usage,
        _ => echo,
    };
    run(agent, text)
}

fn account(agent: &mut Agent, text: &str) -> Go<Value> {
    let home = Path::new(agent.var("FAKE_HOME").expect("$FAKE_HOME")).to_owned();
    let folder = home.join("projects/p");
    let file = folder.join(format!("{}.jsonl", agent.session));
    if ["account limit", "account keep"].contains(&text) {
        std::fs::create_dir_all(&folder).expect("the sessions' folder");
        std::fs::write(&file, "{}\n").expect("the session's file");
    }
    let name = home.file_name().unwrap_or_default().to_string_lossy();
    let has = if file.is_file() { "yes" } else { "no" };
    let mut said = format!("on {name}, session file: {has}");
    if text == "account limit" {
        said += "\nYou've hit your limit · resets 3pm";
    }
    agent.say(&said)?;
    Ok("end_turn".into())
}

fn limit(agent: &mut Agent, _: &str) -> Go<Value> {
    let folder = Path::new(agent.var("FAKE_HOME").expect("$FAKE_HOME")).join("projects/p");
    let file = folder.join(format!("{}.jsonl", agent.session));
    let kept = std::fs::create_dir_all(&folder).and_then(|()| std::fs::write(file, "{}\n"));
    let kept = if kept.is_ok() { "kept" } else { "not kept" };
    agent.say(&format!("{kept}\nYou've hit your limit · resets 3pm"))?;
    Ok("end_turn".into())
}

fn args(agent: &mut Agent, _: &str) -> Go<Value> {
    agent.say(&agent.args.join(" "))?;
    Ok("end_turn".into())
}

fn form(agent: &Agent, message: &str) -> Value {
    let choice = |v: &str| json!({"const": v, "title": v.to_uppercase()});
    json!({"mode": "form", "sessionId": agent.session, "toolCallId": "call-1", "message": message,
        "requestedSchema": {"type": "object", "required": ["color"], "properties": {
            "color": {"type": "string", "title": "Color", "oneOf": [choice("blue"), choice("red")]},
            "tags": {"type": "array", "items": {"anyOf": [choice("a"), choice("b"), choice("c")]}},
            "note": {"type": "string", "title": "Other", "maxLength": 40},
            "count": {"type": "integer", "minimum": 1}}}})
}

fn ask(agent: &mut Agent, text: &str) -> Go<Value> {
    let how = text.strip_prefix("ask").unwrap_or_default().trim();
    if how != "anyway" && !agent.client["elicitation"]["form"].is_object() {
        agent.say("no forms")?;
        return Ok("end_turn".into());
    }
    let mut asks = vec![(201, form(agent, "Which one?\nPick."))];
    if how == "later" {
        let params = &asks[0].1;
        agent.form = Some(json!({"id": 201, "method": "elicitation/create", "params": params}));
        return Ok("end_turn".into());
    }
    match how {
        "two" => asks.push((202, form(agent, "And now?"))),
        "odd" => {
            asks[0].1["requestedSchema"]["properties"]["when"] =
                json!({"type": "date-range", "title": "When", "span": 7});
            let mut url = form(agent, "Sign in");
            url["mode"] = "url".into();
            asks.push((202, url));
        }
        _ => {}
    }
    let shown = how.strip_prefix("while ").map(Path::new);
    if let Some(file) = shown {
        eventually("the file of the form", || file.exists());
    }
    for (id, params) in &asks {
        agent.send(json!({"id": id, "method": "elicitation/create", "params": params}))?;
    }
    if let Some(file) = shown {
        eventually("the form's file to go", || !file.exists());
    }
    if how == "back" || shown.is_some() {
        agent.send(json!({"method": "$/cancel_request", "params": {"requestId": 201}}))?;
    }
    if how == "end" {
        return Ok("end_turn".into());
    }
    let mut stop = "end_turn";
    let mut said = std::collections::BTreeMap::new();
    while said.len() < asks.len() {
        let msg = agent.read()?;
        if msg["method"] == "session/cancel" {
            stop = "cancelled";
        } else if let Some(id) = msg["id"].as_u64().filter(|_| msg.get("method").is_none()) {
            let (action, given) = (&msg["result"]["action"], &msg["result"]["content"]);
            let action = action.as_str().or(msg["error"]["message"].as_str());
            let note = given["note"].as_str().map(|n| n.chars().count());
            let line = format!(
                "{id} {} {} {} {} {}",
                action.unwrap_or_default(),
                given["color"],
                given["tags"],
                json!(note),
                given["when"]
            );
            said.insert(id, line);
        }
    }
    let said: Vec<_> = said.into_values().collect();
    agent.say(&said.join("\n"))?;
    Ok(stop.into())
}

fn auth(agent: &mut Agent, _: &str) -> Go<Value> {
    agent.say("Failed to authenticate: OAuth session expired and could not be refreshed")?;
    agent.until_cancel()
}

fn decoded(base64: &str) -> Vec<u8> {
    let six = |c: u8| match c {
        b'A'..=b'Z' => c - b'A',
        b'a'..=b'z' => c - b'a' + 26,
        b'0'..=b'9' => c - b'0' + 52,
        b'+' => 62,
        b'/' => 63,
        c => panic!("no base64: {c}"),
    };
    assert_eq!(base64.len() % 4, 0, "whole base64");
    let text = base64.trim_end_matches('=').as_bytes();
    let mut bytes = Vec::with_capacity(text.len() * 3 / 4);
    for four in text.chunks(4) {
        let bits = (0..4).fold(0, |bits, n| {
            bits << 6 | u32::from(four.get(n).map_or(0, |c| six(*c)))
        });
        bytes.extend(&bits.to_be_bytes()[1..four.len()]);
    }
    bytes
}

fn blocks(agent: &mut Agent, _: &str) -> Go<Value> {
    let describe = |b: &Value| {
        let str = |v: &Value| v.as_str().unwrap_or("None").to_owned();
        let (kind, mime) = (str(&b["type"]), str(&b["mimeType"]));
        match kind.as_str() {
            "image" | "audio" => {
                let sum = crate::common::sha256(&decoded(&str(&b["data"])));
                format!("{kind} {mime} {sum}")
            }
            "resource" => {
                let r = &b["resource"];
                let text = str(&r["text"]).replace('\n', "\\n");
                format!(
                    "resource {} {} '{text}'",
                    str(&r["mimeType"]),
                    str(&r["uri"])
                )
            }
            _ => {
                let size = b["size"]
                    .as_u64()
                    .map_or("None".to_owned(), |s| s.to_string());
                format!(
                    "resource_link {mime} {} {size} {}",
                    str(&b["uri"]),
                    str(&b["name"])
                )
            }
        }
    };
    let said: Vec<_> = agent.blocks[1..].iter().map(describe).collect();
    agent.say(&said.join("\n"))?;
    Ok("end_turn".into())
}

fn busy(agent: &mut Agent, _: &str) -> Go<Value> {
    let call = |status: &str| json!({"sessionUpdate": "tool_call_update", "toolCallId": "call-2", "status": status});
    agent.update(
        json!({"sessionUpdate": "tool_call", "toolCallId": "call-2", "title": "Build",
        "status": "in_progress"}),
    )?;
    for _ in 0..8 {
        clock::sleep(Duration::from_millis(300));
        agent.update(call("in_progress"))?;
    }
    agent.update(call("completed"))?;
    agent.say("busy done")?;
    Ok("end_turn".into())
}

fn by(agent: &mut Agent, text: &str) -> Go<Value> {
    let mut words = text.split(' ').skip(1);
    let (model, from) = (words.next().unwrap_or_default(), words.next());
    let parent = (from == Some("subagent")).then_some("call-1");
    let update = json!({"sessionUpdate": "agent_message_chunk",
        "_meta": {"fake": {"wrote": {"model": model}, "parent": parent}},
        "content": {"type": "text", "text": format!("by {model}")}});
    if from == Some("child") {
        let params = json!({"sessionId": "sess-child", "update": update});
        agent.send(json!({"method": "session/update", "params": params}))?;
    } else {
        agent.update(update)?;
    }
    Ok("end_turn".into())
}

fn commands(agent: &mut Agent, _: &str) -> Go<Value> {
    let plan = json!({"name": "plan", "description": "Make a plan"});
    let review =
        json!({"name": "review", "description": "Review the diff", "input": {"hint": "files"}});
    for cmds in [json!([plan]), json!([plan]), json!([plan, review])] {
        agent.update(
            json!({"sessionUpdate": "available_commands_update", "availableCommands": cmds}),
        )?;
    }
    agent.say("commands sent")?;
    Ok("end_turn".into())
}

fn echo(agent: &mut Agent, text: &str) -> Go<Value> {
    let model = agent.model.as_str();
    let by = if model == "fast" {
        String::new()
    } else {
        format!("[{model}] ")
    };
    agent.say(&format!("{by}you said: {text}"))?;
    Ok("end_turn".into())
}

fn effort(agent: &mut Agent, text: &str) -> Go<Value> {
    if let Some((_, to)) = text.split_once(' ') {
        to.clone_into(&mut agent.effort);
        let options = agent.options();
        agent.update(json!({"sessionUpdate": "config_option_update", "configOptions": options}))?;
    }
    agent.say(&format!("effort {}", agent.effort))?;
    Ok("end_turn".into())
}

fn env(agent: &mut Agent, text: &str) -> Go<Value> {
    let name = text.get(4..).unwrap_or_default();
    let said = match agent.var(name) {
        Some(value) => format!("{name} has {} chars", value.chars().count()),
        None => format!("no {name}"),
    };
    agent.say(&said)?;
    Ok("end_turn".into())
}

fn talk(server: &Value) -> String {
    let str = |v: &Value| v.as_str().unwrap_or_default().to_owned();
    let host = shed_host::host::given().expect("a host");
    let list = |v: &Value| v.as_array().cloned().unwrap_or_default();
    let env = list(&server["env"]).into_iter();
    let mut child = Program::new(str(&server["command"]))
        .args(list(&server["args"]).iter().map(str))
        .env_clear()
        .envs(host.vars())
        .envs(env.map(|p| (str(&p["name"]), str(&p["value"]))))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .expect("the MCP server starts");
    let _started = runner::Started::of(Some(child.id()));
    let mut input = child.stdin.take().expect("stdin");
    let mut lines = BufReader::new(child.stdout.take().expect("stdout")).lines();
    let mut ask = |id: u64, method: &str, params: Value| {
        let call = json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params});
        writeln!(input, "{call}").expect("asked");
        if id == 1 {
            let ready = json!({"jsonrpc": "2.0", "method": "notifications/initialized"});
            writeln!(input, "{ready}").expect("told");
        }
        loop {
            let line = lines.next().expect("an answer").expect("a line");
            let reply: Value = serde_json::from_str(&line).expect("JSON");
            if reply["id"] == id {
                return reply;
            }
        }
    };
    let hello = json!({"protocolVersion": "2025-03-26", "capabilities": {}, "clientInfo": {"name": "fake"}});
    ask(1, "initialize", hello);
    let tools = list(&ask(2, "tools/list", json!({}))["result"]["tools"]);
    let tools: Vec<_> = tools.iter().map(|t| str(&t["name"])).collect();
    let mut call = |id, tool: &str| {
        let reply = ask(id, "tools/call", json!({"name": tool, "arguments": {}}));
        match reply.get("result") {
            Some(result) => str(&result["content"][0]["text"]),
            None => str(&reply["error"]["message"]),
        }
    };
    let (read, drop) = (call(3, "read"), call(4, "drop"));
    std::mem::drop(input);
    child.wait().expect("it ends");
    let name = str(&server["name"]);
    format!(
        "{name}: tools {}; read {read}; drop {drop}",
        tools.join(",")
    )
}

fn join(agent: &mut Agent, _: &str) -> Go<Value> {
    agent.say("thinking; ")?;
    loop {
        let msg = agent.read()?;
        match msg["method"].as_str().unwrap_or_default() {
            "session/cancel" => return Ok("cancelled".into()),
            "_session/steering" => {}
            method => agent.check(false, || format!("join: {method}"))?,
        }
        let (id, text) = (&msg["id"], agent.steered(&msg["params"])?);
        match text.as_str() {
            "fail" => agent.answer(id, &json!({"outcome": "failed"}))?,
            "refuse" => {
                let error = json!({"code": -32603, "message": "Internal error",
                    "data": {"details": "the session has ended",
                        "debug": {"requestHeaders": {"x-test": "NESTED"}}}});
                agent.send(json!({"id": id, "error": error}))?;
            }
            "late" => {
                agent.late = Some(id.clone());
                return Ok("end_turn".into());
            }
            _ => {
                agent.answer(id, &json!({"outcome": "injected"}))?;
                if text == "blocks" {
                    return blocks(agent, &text);
                }
                agent.say(&format!("joined: {text}"))?;
                return Ok("end_turn".into());
            }
        }
    }
}

fn mcp(agent: &mut Agent, _: &str) -> Go<Value> {
    let stdio = |s: &&Value| s.get("type").is_none_or(|t| t == "stdio");
    let said: Vec<_> = agent.servers.iter().filter(stdio).map(talk).collect();
    agent.say(&said.join("\n"))?;
    Ok("end_turn".into())
}

fn mode(agent: &mut Agent, text: &str) -> Go<Value> {
    let mode = text.split_once(' ').expect("a mode").1;
    mode.clone_into(&mut agent.mode);
    agent.update(json!({"sessionUpdate": "current_mode_update", "currentModeId": mode}))?;
    agent.say(&format!("mode {mode}"))?;
    Ok("end_turn".into())
}

fn asked(agent: &Agent, call: &Value) -> Value {
    json!({"sessionId": agent.session, "toolCall": call, "options": [
        {"optionId": "allow-once", "name": "Allow", "kind": "allow_once"},
        {"optionId": "reject-once", "name": "Reject", "kind": "reject_once"}]})
}

fn pair(agent: &mut Agent, _: &str) -> Go<Value> {
    let calls = [
        (101, "call-a", "Edit a.rs", "x".repeat(5000)),
        (102, "call-b", "Run ls", "ls -la".to_owned()),
    ];
    for (id, call, title, raw) in &calls {
        let tool = json!({"toolCallId": call, "title": title, "kind": "execute",
            "locations": [{"path": format!("/work/{call}.rs"), "line": 3}], "rawInput": {"command": raw}});
        let mut update = json!({"sessionUpdate": "tool_call", "status": "pending"});
        let mut ask = tool.clone();
        for (key, value) in tool.as_object().expect("a tool") {
            update[key] = value.clone();
        }
        agent.update(update)?;
        ask["content"] = json!([{"type": "content", "content": {"type": "text", "text": "diff"}}]);
        let params = asked(agent, &ask);
        agent.send(json!({"id": id, "method": "session/request_permission", "params": params}))?;
    }
    let mut chosen = [None, None];
    while chosen.contains(&None) {
        let msg = agent.read()?;
        let at = calls.iter().position(|(id, ..)| msg["id"] == *id);
        if let Some(at) = at.filter(|_| msg.get("method").is_none()) {
            let option = msg["result"]["outcome"]["optionId"].as_str();
            chosen[at] = Some(option.unwrap_or("cancelled").to_owned());
        }
    }
    let [a, b] = chosen.map(Option::unwrap_or_default);
    for ((_, call, ..), chosen) in calls.iter().zip([&a, &b]) {
        let status = if chosen == "allow-once" {
            "completed"
        } else {
            "failed"
        };
        agent.update(
            json!({"sessionUpdate": "tool_call_update", "toolCallId": call, "status": status}),
        )?;
    }
    agent.say(&format!("call-a {a}, call-b {b}"))?;
    Ok("end_turn".into())
}

fn post(url: &str, headers: &[(&str, &str)], body: &str) -> (String, String) {
    let (host, path) = url
        .strip_prefix("http://")
        .expect("http")
        .split_once('/')
        .expect("a path");
    let line = TcpStream::connect(host).expect("connect");
    line.set_read_timeout(Some(Duration::from_secs(10)))
        .expect("a timeout");
    let heads = headers.iter().map(|(k, v)| format!("{k}: {v}\r\n"));
    let heads = heads.collect::<Vec<_>>().concat();
    let size = body.len();
    write!(&line, "POST /{path} HTTP/1.1\r\nhost: {host}\r\nconnection: close\r\n{heads}content-length: {size}\r\n\r\n{body}")
        .expect("asked");
    let mut answer = BufReader::new(line);
    let (mut head, mut chunked, mut length) = (Vec::new(), false, None);
    loop {
        let mut line = String::new();
        answer.read_line(&mut line).expect("a header");
        let line = line.trim_end().to_ascii_lowercase();
        if line.is_empty() {
            break;
        }
        chunked |= line == "transfer-encoding: chunked";
        length = line
            .strip_prefix("content-length: ")
            .and_then(|l| l.parse().ok())
            .or(length);
        head.push(line);
    }
    let status = head[0].split(' ').nth(1).expect("a status").to_owned();
    let mut body = Vec::new();
    let whole = !chunked;
    while chunked {
        let mut size = String::new();
        answer.read_line(&mut size).expect("a size");
        let size = u64::from_str_radix(size.trim(), 16).expect("a hex size");
        answer
            .by_ref()
            .take(size)
            .read_to_end(&mut body)
            .expect("a chunk");
        answer.read_line(&mut String::new()).expect("its end");
        chunked = size > 0;
    }
    if whole {
        let mut rest = answer.take(length.unwrap_or(u64::MAX));
        rest.read_to_end(&mut body).expect("the body");
    }
    (status, String::from_utf8(body).expect("utf-8"))
}

fn proxy(agent: &mut Agent, text: &str) -> Go<Value> {
    let arg = text.split_once(' ').expect("a path").1;
    if arg == "limit" {
        agent.say("You've hit your limit · resets 3pm")?;
        return Ok("end_turn".into());
    }
    let var = |name| agent.var(name).expect("the proxy's variables").to_owned();
    let (url, key) = (var("FAKE_BASE_URL") + arg, var("FAKE_KEY"));
    let heads = [
        ("x-api-key", &*key),
        ("authorization", "Bearer stale-of-its-own"),
    ];
    let (status, body) = post(&url, &heads, r#"{"model":"opus"}"#);
    agent.say(&format!("proxied {status}: {body}"))?;
    Ok("end_turn".into())
}

fn quota(agent: &mut Agent, text: &str) -> Go<Value> {
    usage(agent, text)?;
    Ok(counted())
}

fn counted() -> Value {
    let counts = json!({"totalTokens": 2050, "inputTokens": 100, "cachedInputTokens": 900,
        "cachedWriteTokens": 1000, "outputTokens": 50, "reasoningOutputTokens": 0});
    json!({"stopReason": "end_turn", "_meta": {"quota": {"token_count": counts}}})
}

fn replay(agent: &mut Agent, _: &str) -> Go<Value> {
    let recorded = agent.arg("--replay").map(std::fs::read_to_string);
    let recorded = recorded
        .map(|r| r.expect("the recording"))
        .unwrap_or_default();
    for (id, line) in (200..).zip(recorded.lines()) {
        let update: Value = serde_json::from_str(line).expect("JSON");
        let Some(asks) = update.get("request_permission") else {
            agent.update(update)?;
            continue;
        };
        let mut params = json!({"sessionId": agent.session});
        for (key, value) in asks.as_object().expect("params") {
            params[key] = value.clone();
        }
        agent.send(json!({"id": id, "method": "session/request_permission", "params": params}))?;
        agent.outcome(id)?;
    }
    Ok("end_turn".into())
}

fn silent(agent: &mut Agent, _: &str) -> Go<Value> {
    agent.until_cancel()
}

fn slow(agent: &mut Agent, _: &str) -> Go<Value> {
    agent.say("thinking")?;
    agent.until_cancel()
}

fn tool(agent: &mut Agent, _: &str) -> Go<Value> {
    agent.update(json!({"sessionUpdate": "plan", "entries": [
        {"content": "Write notes", "priority": "high", "status": "in_progress"}]}))?;
    agent.update(json!({"sessionUpdate": "current_mode_update", "currentModeId": "code"}))?;
    agent.update(
        json!({"sessionUpdate": "tool_call", "toolCallId": "call-1", "title": "Write notes.txt",
        "kind": "edit", "status": "pending"}),
    )?;
    let params = asked(agent, &json!({"toolCallId": "call-1"}));
    agent.send(json!({"id": 100, "method": "session/request_permission", "params": params}))?;
    let outcome = agent.outcome(100)?;
    if outcome["outcome"] == "cancelled" {
        return Ok("cancelled".into());
    }
    let done = |status: &str| json!({"sessionUpdate": "tool_call_update", "toolCallId": "call-1", "status": status});
    if outcome["optionId"] == "allow-once" {
        agent.update(done("completed"))?;
        agent.say("wrote ")?;
        agent.say("notes.txt")?;
    } else {
        agent.update(done("failed"))?;
        agent.say("denied")?;
    }
    Ok("end_turn".into())
}

fn unknown(agent: &mut Agent, _: &str) -> Go<Value> {
    agent.update(json!({"sessionUpdate": "brand_new_kind", "whatever": [1, 2]}))?;
    agent.say("still here")?;
    Ok("end_turn".into())
}

fn usage(agent: &mut Agent, _: &str) -> Go<Value> {
    agent.update(
        json!({"sessionUpdate": "usage_update", "used": 53000, "size": 200_000,
        "cost": {"amount": 0.045, "currency": "USD"}}),
    )?;
    agent.say("counted")?;
    Ok("end_turn".into())
}
