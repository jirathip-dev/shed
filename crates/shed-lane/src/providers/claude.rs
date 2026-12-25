use serde_json::{Map, Value, json};
use shed_proto::{AcpUsage, Provider, Stream, Usage, Window};

use crate::drivers::stream::Wire;
use crate::{Heard, Tool};

pub(crate) fn wire() -> Box<dyn Wire> {
    Box::new(Claude::default())
}

#[derive(Default)]
struct Claude {
    model: Option<String>,
    mode: Option<String>,
    used: u64,
}

impl Wire for Claude {
    fn prompt(&self, text: &str) -> String {
        let content = [json!({"type": "text", "text": text})];
        json!({"type": "user", "message": {"role": "user", "content": content}}).to_string()
    }

    fn heard(&mut self, line: &Value, provider: &Provider) -> Vec<Heard> {
        let Some(record) = provider.stream.as_ref() else {
            return Vec::new();
        };
        let parent = line["parent_tool_use_id"].as_str().map(str::to_owned);
        let main = parent.is_none();
        let mut heard = match (line["type"].as_str(), line["subtype"].as_str()) {
            (Some("system"), Some("init")) if main => self.init(line, provider),
            (Some("user"), _) if line["isReplay"] == true => {
                main.then_some(Heard::Prompted).into_iter().collect()
            }
            (Some("user"), _) => results(line),
            (Some("stream_event"), _) => started(&line["event"], record),
            (Some("assistant"), _) => self.calls(&line["message"], record, main),
            (Some("rate_limit_event"), _) => limit(&line["rate_limit_info"]),
            (Some("result"), _) if main => self.end(line),
            _ => Vec::new(),
        };
        for heard in &mut heard {
            if let Heard::Text { parent: p, .. }
            | Heard::Plan { parent: p, .. }
            | Heard::Tool(Tool { parent: p, .. }) = heard
            {
                p.clone_from(&parent);
            }
        }
        heard
    }

    fn mcp(&self, servers: &[Value]) -> String {
        let pairs = |list: &Value| -> Map<String, Value> {
            let pair = |p: &Value| Some((p["name"].as_str()?.to_owned(), p["value"].clone()));
            list.as_array().into_iter().flatten().filter_map(pair).collect()
        };
        let server = |s: &Value| {
            let name = s["name"].as_str().unwrap_or_default().to_owned();
            let server = match s["type"].as_str().unwrap_or("stdio") {
                "stdio" => {
                    let args = s.get("args").cloned().unwrap_or_else(|| json!([]));
                    json!({"type": "stdio", "command": s["command"], "args": args, "env": pairs(&s["env"])})
                }
                kind => json!({"type": kind, "url": s["url"], "headers": pairs(&s["headers"])}),
            };
            (name, server)
        };
        let servers: Map<String, Value> = servers.iter().map(server).collect();
        json!({ "mcpServers": servers }).to_string()
    }
}

impl Claude {
    fn init(&mut self, line: &Value, record: &Provider) -> Vec<Heard> {
        let mut heard = vec![Heard::Ready];
        let model = line["model"].as_str().map(str::to_owned);
        if model.is_some() && model != self.model {
            self.model.clone_from(&model);
            let models = Some(record.models.clone());
            let commands = None;
            heard.push(Heard::Session { model, models, commands });
        }
        let name = |c: &Value| c.as_str().map(|c| [c.to_owned(), String::new(), String::new()]);
        let commands = line["slash_commands"].as_array().into_iter().flatten();
        let commands = Some(commands.filter_map(name).collect());
        heard.push(Heard::Session { model: None, models: None, commands });
        let mode = line["permissionMode"].as_str().map(str::to_owned);
        if mode.is_some() && mode != self.mode {
            self.mode.clone_from(&mode);
            heard.extend(mode.map(Heard::Mode));
        }
        heard
    }

    fn calls(&mut self, message: &Value, record: &Stream, main: bool) -> Vec<Heard> {
        let usage = &message["usage"];
        let tokens = ["input_tokens", "cache_read_input_tokens", "cache_creation_input_tokens"];
        if main {
            self.used = tokens.iter().filter_map(|k| usage[k].as_u64()).sum();
        }
        let model = message["model"].as_str().filter(|_| main);
        let mut heard: Vec<_> = model.map(|m| Heard::Answered(m.to_owned())).into_iter().collect();
        let calls = message["content"].as_array().into_iter().flatten();
        for call in calls.filter(|c| c["type"] == "tool_use") {
            let (name, input) = (call["name"].as_str().unwrap_or("tool"), &call["input"]);
            let [kind, key] = record.tools.get(name).cloned().unwrap_or_default();
            let title = input[&key].as_str().map_or_else(|| name.to_owned(), str::to_owned);
            let locations = (key.ends_with("_path")).then(|| title.clone().into());
            heard.push(Heard::Tool(Tool {
                id: call["id"].as_str().unwrap_or_default().to_owned(),
                title: Some(title),
                kind: Some(kind).filter(|k| !k.is_empty()),
                status: Some("in_progress".to_owned()),
                locations: locations.into_iter().collect(),
                raw_input: Some(input.clone()),
                parent: None,
                exit_code: None,
            }));
            if let Some([plan, key]) = &record.plan
                && plan == name
            {
                let entries = input[key].as_array().cloned();
                heard.extend(entries.map(|entries| Heard::Plan { entries, parent: None }));
            }
        }
        heard
    }

    fn end(&self, line: &Value) -> Vec<Heard> {
        let usage = &line["usage"];
        let count = |key: &str| usage[key].as_u64().unwrap_or_default();
        let counts = json!({
            "inputTokens": count("input_tokens"),
            "cachedInputTokens": count("cache_read_input_tokens"),
            "cachedWriteTokens": count("cache_creation_input_tokens"),
            "outputTokens": count("output_tokens"),
        });
        let meta = json!({"quota": {"token_count": counts}});
        let mut size = line["modelUsage"].as_object().into_iter().flatten();
        let size = size.find_map(|(_, m)| m["contextWindow"].as_u64());
        let cost = (line["total_cost_usd"].as_f64()).map(|c| json!({"amount": c, "currency": "USD"}));
        let usage = size.map(|size| AcpUsage {
            used: Some(self.used),
            size: Some(size),
            cost,
            turn: None,
            total: None,
        });
        let error = (line["is_error"] == true).then(|| {
            let errors = line["errors"].as_array().into_iter().flatten();
            let errors: Vec<_> = errors.filter_map(Value::as_str).collect();
            (line["result"].as_str()).map_or_else(|| errors.join("; "), str::to_owned).into()
        });
        let stop = line["stop_reason"].as_str().unwrap_or("end_turn").to_owned();
        let meta = meta.as_object().cloned();
        let end = Heard::TurnEnd { stop, error, tokens: None, meta };
        usage.map(|u| Heard::Usage(Some(u))).into_iter().chain([end]).collect()
    }
}

fn tool(id: &Value, status: &str) -> Tool {
    Tool {
        id: id.as_str().unwrap_or_default().to_owned(),
        title: None,
        kind: None,
        status: Some(status.to_owned()),
        locations: Vec::new(),
        raw_input: None,
        parent: None,
        exit_code: None,
    }
}

fn results(line: &Value) -> Vec<Heard> {
    let content = line.pointer("/message/content").and_then(Value::as_array).into_iter().flatten();
    let results = content.filter(|c| c["type"] == "tool_result");
    let shell = &line["tool_use_result"];
    let ran = shell["stdout"].is_string() && shell["interrupted"] != true;
    let heard = |c: &Value| {
        let failed = c["is_error"] == true;
        let mut call = tool(&c["tool_use_id"], if failed { "failed" } else { "completed" });
        let first = c["content"].as_str().and_then(|t| t.lines().next());
        let code = first.and_then(|l| l.strip_prefix("Exit code ")?.parse().ok());
        call.exit_code = if failed { code } else { ran.then_some(0) };
        Heard::Tool(call)
    };
    results.map(heard).collect()
}

fn started(event: &Value, record: &Stream) -> Vec<Heard> {
    let block = &event["content_block"];
    match (event["type"].as_str(), block["type"].as_str()) {
        (Some("content_block_delta"), _) => {
            let delta = event.get("delta").filter(|d| d["type"] == "text_delta");
            let text = delta.and_then(|d| d["text"].as_str());
            let text = text.map(|t| Heard::Text { text: t.to_owned(), parent: None });
            text.into_iter().collect()
        }
        (Some("content_block_start"), Some("tool_use")) => {
            let name = block["name"].as_str().unwrap_or("tool");
            let kind = record.tools.get(name).map(|[kind, _]| kind.clone());
            let mut call = tool(&block["id"], "pending");
            (call.title, call.kind) = (Some(name.to_owned()), kind);
            vec![Heard::Tool(call)]
        }
        _ => Vec::new(),
    }
}

const WINDOWS: [(&str, &str); 4] = [
    ("five_hour", "5h"),
    ("seven_day", "7d"),
    ("seven_day_sonnet", "7d-sonnet"),
    ("seven_day_opus", "7d-opus"),
];

fn window_pct(utilization: &Value) -> Option<u32> {
    let used = (utilization.as_f64()? * 100.0).round().max(0.0);
    format!("{used}").parse().ok()
}

fn limit(info: &Value) -> Vec<Heard> {
    let rejected = info["status"] == "rejected";
    let resets = info["resetsAt"].as_u64().map(|at| at.to_string());
    let top_kind = info["rateLimitType"].as_str();
    let window = |(key, id): &(&str, &str)| {
        if let Some(window) = info["unifiedWindows"].get(key) {
            return Some(Window {
                id: (*id).to_owned(),
                used_pct: window_pct(&window["utilization"])?,
                resets_at: window["resetsAt"].as_u64(),
            });
        }
        (top_kind == Some(*key)).then(|| {
            Some(Window {
                id: (*id).to_owned(),
                used_pct: window_pct(&info["utilization"])?,
                resets_at: info["resetsAt"].as_u64(),
            })
        })?
    };
    let windows: Vec<_> = WINDOWS.iter().filter_map(window).collect();
    let quota = (!windows.is_empty()).then(|| {
        Heard::Quota(Usage {
            windows,
            read_at: shed_core::clock::unix_now(),
            extra: info["isUsingOverage"].as_bool(),
        })
    });
    let limit = rejected.then_some(Heard::Limit(resets));
    quota.into_iter().chain(limit).collect()
}

#[cfg(test)]
#[path = "claude/usage.rs"]
mod usage;

#[cfg(test)]
#[path = "claude/subagent.rs"]
mod subagent;

#[cfg(test)]
#[path = "claude/tests.rs"]
mod tests;
