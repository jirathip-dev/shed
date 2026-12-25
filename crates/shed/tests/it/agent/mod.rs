mod prompts;
mod session;

use std::collections::BTreeMap;
use std::ffi::OsString;
use std::fs::File;
use std::io::{BufRead as _, BufReader, Write as _};
use std::os::unix::net::UnixStream;

use serde_json::{Value, json};
use shed_host::runner::Run;

/// The program the tests run it as.
pub const FAKE: &str = "fake-acp";

struct Exit(i32);
type Go<T> = Result<T, Exit>;

struct Agent {
    args: Vec<String>,
    vars: BTreeMap<OsString, OsString>,
    input: BufReader<UnixStream>,
    stderr: Option<File>,
    session: String,
    model: String,
    effort: String,
    mode: String,
    blocks: Vec<Value>,
    servers: Vec<Value>,
    kept: Vec<Value>,
    client: Value,
    form: Option<Value>,
    late: Option<Value>,
}

/// Runs it, as a [`shed_host::runner::Stand`].
pub fn stand(run: Run) -> i32 {
    let host = shed_host::host::given().expect("a stand-in has a host");
    let pid = host.pid().expect("a stand-in has a pid");
    let unique = run.args.iter().any(|a| a == "--unique");
    let from = run.args.iter().skip_while(|a| *a != "--effort-from").nth(1);
    let effort = from.map_or("low", String::as_str).to_owned();
    let mut agent = Agent {
        args: run.args,
        vars: host.vars().clone(),
        input: BufReader::new(run.line),
        stderr: run.stderr,
        session: if unique {
            format!("sess-{pid}")
        } else {
            "sess-1".to_owned()
        },
        model: "fast".to_owned(),
        effort,
        mode: "default".to_owned(),
        blocks: Vec::new(),
        servers: Vec::new(),
        kept: Vec::new(),
        client: Value::Null,
        form: None,
        late: None,
    };
    loop {
        if let Err(Exit(code)) = agent.turn() {
            return code;
        }
    }
}

fn is_list(v: &Value, each: impl Fn(&Value) -> bool) -> bool {
    v.as_array().is_some_and(|l| l.iter().all(each))
}

impl Agent {
    fn has(&self, flag: &str) -> bool {
        self.args.iter().any(|a| a == flag)
    }

    fn arg(&self, flag: &str) -> Option<&str> {
        let at = self.args.iter().position(|a| a == flag)?;
        Some(&self.args[at + 1])
    }

    fn json(&self, flag: &str) -> Option<Value> {
        let text = std::fs::read_to_string(self.arg(flag)?).expect("the flag's file");
        Some(serde_json::from_str(&text).expect("the flag's JSON"))
    }

    fn caps(&self, flag: &str) -> Vec<String> {
        let caps = self.arg(flag).unwrap_or_default().split(',');
        caps.map(str::to_owned).collect()
    }

    fn var(&self, name: &str) -> Option<&str> {
        self.vars.get(&OsString::from(name))?.to_str()
    }

    fn check(&mut self, ok: bool, why: impl FnOnce() -> String) -> Go<()> {
        if ok {
            return Ok(());
        }
        if let Some(stderr) = &mut self.stderr {
            writeln!(stderr, "fake-acp: {}", why()).ok();
        }
        Err(Exit(3))
    }

    fn write(&mut self, text: &[u8]) -> Go<()> {
        self.input.get_mut().write_all(text).map_err(|_| Exit(1))
    }

    fn send(&mut self, mut msg: Value) -> Go<()> {
        msg["jsonrpc"] = "2.0".into();
        self.write(format!("{msg}\n").as_bytes())
    }

    fn answer(&mut self, id: &Value, result: &Value) -> Go<()> {
        self.send(json!({"id": id, "result": result}))
    }

    fn notify(&mut self, update: &Value) -> Go<()> {
        let params = json!({"sessionId": self.session, "update": update});
        self.send(json!({"method": "session/update", "params": params}))
    }

    fn update(&mut self, update: Value) -> Go<()> {
        self.notify(&update)?;
        self.kept.push(update);
        Ok(())
    }

    fn say(&mut self, text: &str) -> Go<()> {
        self.update(json!({"sessionUpdate": "agent_message_chunk",
            "content": {"type": "text", "text": text}}))
    }

    fn keep(&mut self) {
        let kept = std::mem::take(&mut self.kept);
        if let Some(history) = self.arg("--history") {
            let mut file = File::options().append(true).create(true).open(history);
            let file = file.as_mut().expect("the history file");
            for update in &kept {
                writeln!(file, "{update}").expect("kept");
            }
        }
    }

    fn read(&mut self) -> Go<Value> {
        let mut line = String::new();
        if !matches!(self.input.read_line(&mut line), Ok(1..)) || !line.ends_with('\n') {
            return Err(Exit(0));
        }
        let msg: Value = serde_json::from_str(&line).expect("JSON from shed");
        self.check(msg["jsonrpc"] == "2.0", || {
            format!("not JSON-RPC 2.0: {line}")
        })?;
        if msg["method"] == "session/cancel" {
            let id = "session/cancel must be a notification";
            self.check(msg.get("id").is_none_or(Value::is_null), || id.to_owned())?;
            let ours = msg["params"]["sessionId"] == *self.session;
            self.check(ours, || "session/cancel: sessionId".to_owned())?;
        }
        Ok(msg)
    }

    fn until_cancel(&mut self) -> Go<Value> {
        while self.read()?["method"] != "session/cancel" {}
        Ok("cancelled".into())
    }

    fn outcome(&mut self, id: u64) -> Go<Value> {
        loop {
            let msg = self.read()?;
            if msg["id"] == id && msg.get("method").is_none() {
                let outcome = msg["result"]["outcome"].clone();
                let kind = outcome["outcome"].as_str().unwrap_or_default();
                let known = ["selected", "cancelled"].contains(&kind);
                self.check(known, || format!("outcome: {outcome}"))?;
                let picked = kind != "selected" || outcome["optionId"].is_string();
                self.check(picked, || "selected needs optionId".to_owned())?;
                return Ok(outcome);
            }
        }
    }

    fn efforts(&self) -> Vec<&'static str> {
        if self.has("--effort-from") {
            vec!["default", "low", "medium", "high"]
        } else if self.has("--effort-option") {
            vec!["low", "high"]
        } else {
            Vec::new()
        }
    }

    fn options(&self) -> Value {
        let option = |id: &str, name: &str, category: &str, now: &str, all: &[[&str; 2]]| {
            let pair = |[value, name]: &[&str; 2]| json!({"value": value, "name": name});
            let all: Vec<_> = all.iter().map(pair).collect();
            json!({"id": id, "name": name, "category": category, "type": "select",
                "currentValue": now, "options": all})
        };
        let models = [["fast", "Fast"], ["smart", "Smart"]];
        let mut options = vec![option("model", "Model", "model", &self.model, &models)];
        let efforts = self.efforts().into_iter().map(|e| [e, e]);
        let efforts: Vec<_> = efforts.collect();
        if !efforts.is_empty() {
            let effort = option("effort", "Effort", "thought_level", &self.effort, &efforts);
            options.push(effort);
        }
        options.into()
    }

    fn session(&self, mut result: Value) -> Value {
        result["configOptions"] = self.options();
        if self.has("--modes") {
            let modes = json!([
                {"id": "default", "name": "Default", "description": "Ask before edits"},
                {"id": "plan", "name": "Plan", "description": "Plan only, no edits"},
                {"id": "auto", "name": "Auto"}]);
            result["modes"] = json!({"currentModeId": self.mode, "availableModes": modes});
        }
        result
    }

    fn turn(&mut self) -> Go<()> {
        let msg = self.read()?;
        let (id, params) = (&msg["id"], &msg["params"]);
        let ours = params["sessionId"] == *self.session;
        let (sessions, method) = (self.has("--sessions"), msg["method"].as_str());
        match method.unwrap_or_default() {
            "initialize" => self.initialize(id, params),
            "" if msg["result"]["action"] == "cancel" => Ok(()),
            "session/list" if sessions => {
                let result = if params["cursor"] == "p2" {
                    json!({"sessions": [{"sessionId": "sess-2", "cwd": "/work", "title": "Second"}]})
                } else {
                    json!({"sessions": [{"sessionId": "sess-1", "cwd": "/work", "title": "First",
                        "updatedAt": "2026-11-01T10:00:00Z"}], "nextCursor": "p2"})
                };
                self.answer(id, &result)
            }
            "session/close" => {
                if let Some(closed) = self.arg("--closed") {
                    let file = File::options().append(true).create(true).open(closed);
                    let id = params["sessionId"].as_str().unwrap_or_default();
                    writeln!(file.expect("the closed file"), "{id}").expect("written");
                }
                let why = "session/close without sessionCapabilities.close";
                self.check(sessions, || why.to_owned())?;
                self.answer(id, &json!({}))
            }
            "session/new" => {
                self.check_session("session/new", params, &["cwd", "mcpServers"])?;
                self.answer(id, &self.session(json!({"sessionId": self.session})))
            }
            "session/load" => self.load(id, params),
            "session/set_mode" => {
                let mode = params["modeId"].as_str().unwrap_or_default().to_owned();
                let known = self.has("--modes") && ["default", "plan", "auto"].contains(&&*mode);
                self.check(ours && known, || format!("set_mode: {params}"))?;
                self.mode = mode;
                self.answer(id, &json!({}))
            }
            "session/set_config_option" => {
                self.check(ours, || "set_config_option: sessionId".to_owned())?;
                self.set(id, params)
            }
            "session/prompt" => {
                self.check(ours, || "session/prompt: sessionId".to_owned())?;
                self.prompt(id, params)
            }
            "_session/steering" => {
                self.steered(params)?;
                self.answer(id, &json!({"outcome": "promptRequired"}))
            }
            "session/cancel" => Ok(()),
            _ => self.check(false, || format!("unexpected message: {msg}")),
        }
    }
}
