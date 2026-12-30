use std::collections::BTreeMap;
use std::fs::{self, File};
use std::io::{BufRead as _, BufReader};
use std::os::unix::fs::PermissionsExt as _;
use std::path::Path;

use serde_json::{Value, json};
use shed_host::runner::{Run, Woke};

use super::shell::FOREVER;
use super::{appended, complains, says, var};

fn is(args: &[String], script: &str) -> bool {
    (args.first()).is_some_and(|a| Path::new(a).file_name().is_some_and(|f| f == script))
}

/// Whether [`python3`] can run it.
pub fn known(args: &[String]) -> bool {
    is(args, "replay.py") || is(args, "fake_stream.py")
}

/// `python3` with one of the agents beside these tests.
pub fn python3(run: &Run) -> i32 {
    let replays = is(&run.args, "replay.py");
    let agent = if replays { replay } else { stream };
    agent(run).err().unwrap_or(0)
}

fn send(run: &Run, value: &Value) -> Result<(), i32> {
    match says(&run.line, &format!("{value}\n")) {
        0 => Ok(()),
        code => Err(code),
    }
}

fn heard(run: &Run) -> impl Iterator<Item = Value> {
    let line = run.line.try_clone().expect("its line");
    let lines = BufReader::new(line).lines().map_while(Result::ok);
    lines.map(|l| serde_json::from_str(&l).expect("JSON from shed"))
}

fn replay(run: &Run) -> Result<(), i32> {
    let text = fs::read_to_string(&run.args[1]).map_err(|_| 1)?;
    let entries = text.lines().skip(1);
    let entries = entries.map(|l| serde_json::from_str(l).expect("a recorded line"));
    let entries: Vec<Value> = entries.collect();
    let mut ids: BTreeMap<String, Value> = BTreeMap::new();
    let mut at = 0;
    let emit = |at: &mut usize, ids: &BTreeMap<String, Value>| {
        while let Some(out) = entries.get(*at).and_then(|e| e.get("out")) {
            let mut out = out.clone();
            let shed_s = ids.get(&out["id"].to_string());
            if let Some(id) = shed_s.filter(|_| out.get("method").is_none()) {
                out["id"] = id.clone();
            }
            send(run, &out)?;
            *at += 1;
        }
        Ok::<(), i32>(())
    };
    emit(&mut at, &ids)?;
    for msg in heard(run) {
        let method = msg.get("method");
        let same = |e: &Value| e.get("in").is_some_and(|m| m.get("method") == method);
        let next = entries[at..].iter().position(same);
        let asks = method.is_some() && msg.get("id").is_some();
        let Some(next) = next else {
            if let Some(method) = method.and_then(Value::as_str).filter(|_| asks) {
                let why = format!("{method} is not in the recording");
                let error = json!({"code": -32601, "message": why});
                let no = json!({"jsonrpc": "2.0", "id": msg["id"], "error": error});
                send(run, &no)?;
            }
            continue;
        };
        if asks {
            let recorded = entries[at + next]["in"]["id"].to_string();
            ids.insert(recorded, msg["id"].clone());
        }
        at += next + 1;
        emit(&mut at, &ids)?;
    }
    Ok(())
}

fn begins(id: &str, title: &str) -> Value {
    let tool = json!({"id": id, "title": title, "kind": "execute", "status": "in_progress"});
    json!({"tool": tool})
}

fn stream(run: &Run) -> Result<(), i32> {
    let args = &run.args[1..];
    let arg = |name: &str| {
        let at = args.iter().position(|a| a == name)?;
        args.get(at + 1).map(String::as_str)
    };
    appended(Path::new(arg("--log").ok_or(1)?), &json!(args).to_string());
    let session = arg("--session-id").or(arg("--resume")).ok_or(1)?;
    let saved = Path::new(arg("--store").ok_or(1)?).join(session);
    if arg("--resume").is_some() != saved.exists() {
        let why = if saved.exists() {
            format!("Session ID {session} is already in use")
        } else {
            format!("No conversation found with session ID: {session}")
        };
        return Err(complains(run, &why));
    }
    let mcp = arg("--mcp-config").map(|file| {
        let mode = fs::metadata(file).expect("the MCP file").permissions();
        let text = fs::read_to_string(file).expect("the MCP file");
        format!("0o{:o} {text}", mode.mode() & 0o777)
    });
    let say = |value: Value| send(run, &value);
    if arg("--resume").is_some() {
        say(json!({"turn_end": {"stop": "tidied"}}))?;
    }
    let mut ready = false;
    for line in heard(run) {
        let prompt = line["prompt"].as_str().unwrap_or_default();
        let kept = File::options().append(true).create(true).open(&saved);
        kept.map_err(|_| 1)?;
        if !std::mem::replace(&mut ready, true) {
            say(json!("ready"))?;
        }
        say(json!("prompted"))?;
        let mut words = prompt.split_whitespace();
        let reply = match (prompt, words.next()) {
            ("tool", _) => {
                say(begins("t1", "Build"))?;
                say(json!({"tool": {"id": "t1", "status": "completed", "output": "built it\n"}}))?;
                json!("built")
            }
            ("slow", _) => {
                say(begins("t2", "Sleep"))?;
                say(json!({"text": {"text": "thinking"}}))?;
                let ended = run.wait(None, FOREVER) == Woke::End;
                return Err(i32::from(ended));
            }
            ("mcp", _) => json!(mcp),
            (_, Some("by")) => {
                say(json!({"answered": words.next()}))?;
                json!(prompt)
            }
            (_, Some("env")) => {
                let name = words.next().unwrap_or("WRAPPED");
                let set = var(name).unwrap_or("None".to_owned());
                json!(format!("{name}={set}"))
            }
            _ => {
                let model = arg("--model").unwrap_or("default");
                json!(format!("[{model}] you said: {prompt}"))
            }
        };
        say(json!({"text": {"text": reply}}))?;
        say(json!({"turn_end": {"stop": "end_turn"}}))?;
    }
    Ok(())
}
