use std::collections::BTreeSet;

use serde_json::{Map, Value, json};

use super::{Agent, Go, is_list, prompts};

impl Agent {
    fn check_mcp(&mut self, method: &str, servers: &Value) -> Go<()> {
        let pairs = |l: &Value| {
            is_list(l, |p| {
                let keys = p
                    .as_object()
                    .map(|p| p.keys().map(String::as_str).collect());
                keys == Some(BTreeSet::from(["name", "value"]))
            })
        };
        let caps = self.caps("--mcp-caps");
        for s in servers.as_array().into_iter().flatten() {
            let kind = s["type"].as_str().unwrap_or("stdio");
            let named = s["name"].is_string();
            self.check(named, || format!("{method}: mcpServers name: {s}"))?;
            if kind == "stdio" {
                let fits = s["command"].is_string() && s["args"].is_array() && pairs(&s["env"]);
                self.check(fits, || format!("{method}: stdio server: {s}"))?;
            } else {
                let can = caps.iter().any(|c| c == kind);
                self.check(can, || format!("{method}: {kind} server not advertised"))?;
                let fits = s["url"].is_string() && pairs(&s["headers"]);
                self.check(fits, || format!("{method}: {kind} server: {s}"))?;
            }
        }
        let want = self.json("--mcp").unwrap_or_else(|| json!([]));
        let same = self.has("--mcp-any") || *servers == want;
        self.check(same, || format!("{method}: mcpServers {servers} != {want}"))?;
        self.servers = servers.as_array().cloned().unwrap_or_default();
        Ok(())
    }

    fn check_keys(&mut self, method: &str, params: &Map<String, Value>, keys: &[&str]) -> Go<()> {
        let meta = self.json("--meta");
        let mut want: BTreeSet<&str> = keys.iter().copied().collect();
        want.extend(meta.as_ref().map(|_| "_meta"));
        let got: BTreeSet<&str> = params.keys().map(String::as_str).collect();
        let same = got == want;
        self.check(same, || format!("{method}: keys {got:?} != {want:?}"))?;
        let given = params.get("_meta");
        self.check(given == meta.as_ref(), || {
            format!("{method}: _meta {given:?} != {meta:?}")
        })
    }

    pub(super) fn check_session(&mut self, method: &str, params: &Value, keys: &[&str]) -> Go<()> {
        let cwd = params["cwd"].as_str().is_some_and(|c| c.starts_with('/'));
        self.check(cwd, || format!("{method}: absolute cwd"))?;
        self.check_mcp(method, &params["mcpServers"])?;
        self.check_keys(method, params.as_object().expect("params"), keys)
    }

    pub(super) fn initialize(&mut self, id: &Value, params: &Value) -> Go<()> {
        self.check(id.is_number() || id.is_string(), || {
            "initialize: id".to_owned()
        })?;
        let one = params["protocolVersion"] == 1;
        self.check(one, || "initialize: protocolVersion 1".to_owned())?;
        self.client = params["clientCapabilities"].clone();
        let caps = self.client.is_object();
        self.check(caps, || "initialize: clientCapabilities".to_owned())?;
        let of = |flag: &str, all: &[&str]| -> Map<String, Value> {
            let caps = self.caps(flag);
            let has = |k: &&str| ((*k).to_owned(), caps.iter().any(|c| c == k).into());
            all.iter().map(has).collect()
        };
        let sessions = self.has("--sessions");
        let mut caps = json!({
            "loadSession": self.has("--history") || sessions,
            "mcpCapabilities": of("--mcp-caps", &["http", "sse"]),
            "promptCapabilities": of("--prompt-caps", &["image", "audio", "embeddedContext"]),
        });
        if sessions {
            caps["sessionCapabilities"] = json!({"list": {}, "close": {}});
        }
        let version = if self.has("--v2") { 2 } else { 1 };
        let mut result =
            json!({"protocolVersion": version, "agentCapabilities": caps, "authMethods": []});
        if self.has("--steer") {
            result["_meta"] = json!({"steering": {"supported": true}});
        }
        self.answer(id, &result)
    }

    pub(super) fn load(&mut self, id: &Value, params: &Value) -> Go<()> {
        let sessions = self.has("--sessions");
        let can = self.has("--history") || sessions;
        self.check(can, || "session/load without loadSession".to_owned())?;
        let session = params["sessionId"].as_str().unwrap_or_default().to_owned();
        let known =
            session == self.session || sessions && ["sess-1", "sess-2"].contains(&&*session);
        let known = known || self.has("--unique");
        self.check(known, || "session/load: sessionId".to_owned())?;
        self.session = session;
        self.check_session("session/load", params, &["sessionId", "cwd", "mcpServers"])?;
        let history = self.arg("--history").map(std::fs::read_to_string);
        for line in history.and_then(Result::ok).unwrap_or_default().lines() {
            self.notify(&serde_json::from_str(line).expect("a kept update"))?;
        }
        self.answer(id, &self.session(json!({})))
    }

    pub(super) fn set(&mut self, id: &Value, params: &Value) -> Go<()> {
        let value = params["value"].as_str().unwrap_or_default();
        match (params["configId"].as_str().unwrap_or_default(), value) {
            ("model", "fast" | "smart") => value.clone_into(&mut self.model),
            ("effort", effort) if self.efforts().contains(&effort) => {
                effort.clone_into(&mut self.effort);
            }
            _ => {
                let error = json!({"code": -32602, "message": format!("no model {params}")});
                return self.send(json!({"id": id, "error": error}));
            }
        }
        self.answer(id, &json!({"configOptions": self.options()}))
    }

    pub(super) fn take(&mut self, method: &str, params: &Value) -> Go<String> {
        let blocks = params["prompt"].as_array().cloned().unwrap_or_default();
        self.check(!blocks.is_empty(), || format!("{method}: prompt blocks"))?;
        let first = blocks[0]["type"] == "text" && blocks[0]["text"].is_string();
        self.check(first, || format!("{method}: a text block first"))?;
        let caps = self.caps("--prompt-caps");
        for b in &blocks {
            let kind = b["type"].as_str().unwrap_or_default();
            let need = match kind {
                "image" | "audio" => Some(kind),
                "resource" => Some("embeddedContext"),
                "resource_link" | "text" => None,
                _ => {
                    self.check(false, || format!("{method}: block {b}"))?;
                    None
                }
            };
            let can = need.is_none_or(|n| caps.iter().any(|c| c == n));
            self.check(can, || format!("{method}: {kind} not advertised"))?;
        }
        let text = blocks[0]["text"].as_str().unwrap_or_default().to_owned();
        self.blocks = blocks;
        self.kept.push(json!({"sessionUpdate": "user_message_chunk",
            "content": {"type": "text", "text": text}}));
        Ok(text)
    }

    pub(super) fn steered(&mut self, params: &Value) -> Go<String> {
        let why = || "_session/steering not advertised".to_owned();
        self.check(self.has("--steer"), why)?;
        let ours = params["sessionId"] == *self.session;
        self.check(ours, || "_session/steering: sessionId".to_owned())?;
        let meta = json!({"steering": {"idleBehavior": "promptRequired"}});
        let same = params["_meta"] == meta;
        self.check(same, || format!("_session/steering: _meta {params}"))?;
        self.take("_session/steering", params)
    }

    pub(super) fn prompt(&mut self, id: &Value, params: &Value) -> Go<()> {
        let text = self.take("session/prompt", params)?;
        let result = prompts::run(self, &text)?;
        self.keep();
        if let Some(error) = result.get("error") {
            return self.send(json!({"id": id, "error": error}));
        }
        let result = if result.is_object() {
            result
        } else {
            json!({"stopReason": result})
        };
        self.answer(id, &result)?;
        if let Some(steer) = self.late.take() {
            let idle = json!({"outcome": "promptRequired", "reason": "noRunningTurn"});
            self.answer(&steer, &idle)?;
        }
        self.form.take().map_or(Ok(()), |form| self.send(form))
    }
}
