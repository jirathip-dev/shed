use std::collections::BTreeMap;
use std::fs;
use std::io::{self, BufRead as _, BufReader, Read as _, Write as _};
use std::net::TcpStream;
use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::time::Duration;

use serde_json::{Value, json};
use shed_host::runner::{Run, Woke};

use super::{Go, NAP, appended, exit, says, until};

const ANSWERS: Duration = Duration::from_secs(30);
const LISTS: Duration = Duration::from_secs(3);

/// The agent a machine runs: it says what it was started with, and calls the model through the tunnel.
pub struct Agent<'a> {
    run: &'a Run,
    input: BufReader<UnixStream>,
    vars: BTreeMap<String, String>,
    how: Value,
}

impl<'a> Agent<'a> {
    pub fn new(
        run: &'a Run,
        input: BufReader<UnixStream>,
        args: &[String],
        vars: BTreeMap<String, String>,
    ) -> Self {
        let offers = vars.contains_key("CLOUDTEST_OPTIONS");
        let model = vars.get("CLOUDTEST_MODEL").map(String::as_str);
        let model = if offers { Some("plain") } else { model };
        let how = json!({"cwd": null, "loaded": false, "args": args,
            "env": vars.keys().collect::<Vec<_>>(), "model": model, "effort": null});
        Self {
            run,
            input,
            vars,
            how,
        }
    }

    fn home(&self, name: &str) -> PathBuf {
        PathBuf::from(&self.vars["HOME"]).join(name)
    }

    fn session(&self) -> PathBuf {
        PathBuf::from(&self.vars["CLOUDTEST_HOME"]).join("session")
    }

    fn lists(&self) -> Vec<(&'static str, &'static str, Vec<&'static str>)> {
        let Some(offers) = self.vars.get("CLOUDTEST_OPTIONS") else {
            return Vec::new();
        };
        let mut models = vec!["plain"];
        if !self.home("retired").exists() {
            models.push("smart");
        }
        let mut all = vec![("model", "model", models)];
        if offers == "effort" && self.how["model"] == "smart" {
            all.push(("effort", "thought_level", vec!["low", "high"]));
        }
        all
    }

    fn options(&self) -> Value {
        let lists = self.lists().into_iter();
        let all = lists.map(|(id, category, listed)| {
            let listed = listed.iter().map(|v| json!({"value": v, "name": v}));
            json!({"id": id, "name": id, "category": category, "type": "select",
                "currentValue": self.how[id], "options": listed.collect::<Vec<_>>()})
        });
        all.collect()
    }

    fn pick(&mut self, option: &str, value: &str) -> bool {
        let listed = |(id, _, all): &(&str, _, Vec<&str>)| *id == option && all.contains(&value);
        if !self.lists().iter().any(listed) {
            return false;
        }
        self.how[option] = value.into();
        if option == "model" {
            let efforts = self.lists().len() > 1;
            self.how["effort"] = efforts.then_some("low").into();
        }
        true
    }

    fn send(&mut self, mut msg: Value) -> Go<()> {
        msg["jsonrpc"] = "2.0".into();
        let line = self.input.get_mut();
        Ok(line.write_all(format!("{msg}\n").as_bytes())?)
    }

    fn says(&mut self, text: &str) -> Go<()> {
        let update = json!({"sessionUpdate": "agent_message_chunk",
            "content": {"type": "text", "text": text}});
        let params = json!({"sessionId": "s-1", "update": update});
        self.send(json!({"method": "session/update", "params": params}))
    }

    fn call(&self, path: &str, body: &str, wait: Duration) -> io::Result<String> {
        let url = &self.vars["CLOUDTEST_URL"];
        let (at, port) = url.rsplit_once(':').expect("a port");
        let host = at.rsplit('/').next().unwrap_or_default();
        let port = fs::read_to_string(self.home(".ports").join(port))?;
        let mut line = TcpStream::connect(format!("{host}:{port}"))?;
        line.set_read_timeout(Some(wait)).ok();
        let method = if body.is_empty() { "GET" } else { "POST" };
        let key = &self.vars["CLOUDTEST_KEY"];
        let size = body.len();
        write!(
            line,
            "{method} /v1/{path} HTTP/1.0\r\nHost: {host}:{port}\r\nAuthorization: Bearer {key}\r\n\
             Content-Length: {size}\r\n\r\n{body}"
        )?;
        let mut got = BufReader::new(line);
        let mut head = String::new();
        got.read_line(&mut head)?;
        let Some(status) = head.split(' ').nth(1).map(str::to_owned) else {
            let why = "Remote end closed connection without response";
            return Err(io::Error::other(why));
        };
        let mut size = None;
        loop {
            head.clear();
            got.read_line(&mut head)?;
            if !head.contains(':') {
                break;
            }
            let length = head.to_lowercase();
            let length = length.strip_prefix("content-length:").map(str::trim);
            size = size.or(length.and_then(|n| n.parse().ok()));
        }
        let mut said = String::new();
        let mut body = got.take(size.unwrap_or(u64::MAX));
        body.read_to_string(&mut said)?;
        let refused = (status != "200").then(|| format!("{status} {said}"));
        Ok(refused.unwrap_or(said))
    }

    fn unlisted(&self) -> bool {
        let login = PathBuf::from(&self.vars["CLOUDTEST_HOME"]).join("auth.json");
        let Ok(login) = fs::read_to_string(login) else {
            return false;
        };
        let login: Value = serde_json::from_str(&login).expect("the login");
        let picked = &login["tokens"]["account_id"];
        let list = || self.call(&self.vars["CLOUDTEST_LIST"], "", LISTS);
        !picked.is_null()
            && list().is_ok_and(|list| {
                let list: Value = serde_json::from_str(&list).expect("the list");
                let all = list["accounts"].as_array().expect("accounts");
                all.iter().all(|a| a["id"] != *picked)
            })
    }

    fn until(&self, name: &str) -> Go<()> {
        let file = self.home(name);
        until(self.run, || file.exists())
    }

    fn refuses(&mut self, id: &Value, error: &Value) -> Go<()> {
        self.send(json!({"id": id, "error": error}))
    }

    fn answer(&mut self, id: &Value, result: &Value) -> Go<()> {
        self.send(json!({"id": id, "result": result}))
    }

    fn frail(&mut self, id: &Value, word: &str) -> Go<Option<String>> {
        let called = if self.home("cut").exists() {
            Err(io::Error::other("[Errno 61] Connection refused"))
        } else {
            self.call(word, "", ANSWERS)
        };
        let why = match called {
            Ok(said) => return Ok(Some(said)),
            Err(_) if word == "misset" => "invalid configuration: no such model".to_owned(),
            Err(e) => format!("API Error: {e}"),
        };
        self.until(word)?;
        if word == "quits" {
            self.says(&why)?;
            self.answer(id, &json!({"stopReason": "end_turn"}))?;
        } else {
            self.refuses(id, &json!({"code": -32603, "message": why}))?;
        }
        fs::write(self.home("gave-up"), "")?;
        Ok(None)
    }

    fn prompt(&mut self, id: &Value, text: &str) -> Go<()> {
        let word = text.split(' ').next().unwrap_or_default();
        appended(&self.home("prompts"), word);
        let said = match word {
            "leave" => return exit(0),
            "frail" | "quits" | "misset" => match self.frail(id, word)? {
                Some(said) => said,
                None => return Ok(()),
            },
            "patient" => loop {
                if let Ok(said) = self.call(word, "", ANSWERS) {
                    break said;
                }
                if self.run.wait(None, NAP) == Woke::End {
                    return exit(1);
                }
            },
            _ => {
                if word == "hang" {
                    self.until("never")?;
                }
                if word == "busy" {
                    for _ in 0..3 {
                        self.call("busy", "{}", ANSWERS)?;
                    }
                    self.until("open")?;
                    self.call("hello", "{}", ANSWERS)?;
                    self.until("end")?;
                }
                self.call(word, "", ANSWERS)?
            }
        };
        if word == "limit" {
            self.says(&said)?;
        } else {
            self.says(&format!("{said}\n{}", self.how))?;
        }
        self.answer(id, &json!({"stopReason": "end_turn"}))
    }

    fn turn(&mut self, msg: &Value) -> Go<()> {
        let (id, params) = (&msg["id"], &msg["params"]);
        let of = |name: &str| params[name].as_str().unwrap_or_default().to_owned();
        match msg["method"].as_str().unwrap_or_default() {
            "initialize" => {
                let able = json!({"protocolVersion": 1,
                    "agentCapabilities": {"loadSession": true}, "authMethods": []});
                self.answer(id, &able)
            }
            "session/new" if self.unlisted() => {
                let why = json!({"details": "selected workspace missing from routing discovery"});
                let error = json!({"code": -32603, "message": "Internal error", "data": why});
                self.refuses(id, &error)
            }
            "session/new" => {
                fs::write(self.session(), "s-1")?;
                self.how["cwd"] = params["cwd"].clone();
                self.how["mcp"] = params["mcpServers"].clone();
                let made = json!({"sessionId": "s-1", "configOptions": self.options()});
                self.answer(id, &made)
            }
            "session/load" => {
                let kept = fs::read_to_string(self.session()).unwrap_or_default();
                if kept != of("sessionId") {
                    return says("no such session");
                }
                self.how["cwd"] = params["cwd"].clone();
                self.how["loaded"] = true.into();
                self.answer(id, &json!({"configOptions": self.options()}))
            }
            "session/set_config_option" => {
                let option = of("configId");
                if !self.pick(&option, &of("value")) {
                    let why = format!("no such {option}");
                    return self.refuses(id, &json!({"code": -32602, "message": why}));
                }
                self.answer(id, &json!({"configOptions": self.options()}))
            }
            "session/prompt" => {
                let text = params["prompt"][0]["text"].as_str().unwrap_or_default();
                self.prompt(id, text)
            }
            _ if id.is_null() => Ok(()),
            _ => self.answer(id, &json!({})),
        }
    }

    pub fn serves(mut self) -> Go<()> {
        let mut line = String::new();
        while self.input.read_line(&mut line)? > 0 {
            let msg = serde_json::from_str(&line).expect("JSON from shed");
            self.turn(&msg)?;
            line.clear();
        }
        Ok(())
    }
}
