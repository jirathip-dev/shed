use super::{Acp, AcpResult, Asked};
use crate::{Ask, Failed, Heard, Tool};
use agent_client_protocol::schema::ProtocolVersion;
use agent_client_protocol::v1::ConnectionTo;
use agent_client_protocol::v1::schema::{
    AgentCapabilities, AuthenticateRequest, AvailableCommandInput, ContentBlock, ContentChunk,
    Implementation, InitializeRequest, Meta, PromptResponse, RequestPermissionOutcome,
    RequestPermissionRequest, RequestPermissionResponse, SelectedPermissionOutcome,
    SessionConfigKind as Kind, SessionConfigOption, SessionConfigOptionCategory as Category,
    SessionConfigSelect, SessionConfigSelectOption, SessionConfigSelectOptions as Choices,
    SessionMode, SessionModeState, SessionNotification, SessionUpdate, ToolCallUpdate,
    Usage as PromptUsage,
};
use agent_client_protocol::{Agent, Error, JsonRpcMessage as _};
use serde::Serialize;
use serde_json::Value;
use shed_proto::{ApprovalOption, ModelUsed, Tokens};

pub(super) fn select<'o>(
    options: &'o [SessionConfigOption],
    of: &Category,
) -> Option<(&'o SessionConfigOption, &'o SessionConfigSelect)> {
    options.iter().find_map(|o| match (&o.category, &o.kind) {
        (Some(c), Kind::Select(s)) if c == of => Some((o, s)),
        _ => None,
    })
}

pub(super) fn current(options: &[SessionConfigOption], of: &Category) -> Option<String> {
    select(options, of).map(|(_, select)| select.current_value.to_string())
}

pub(super) fn choices(select: &SessionConfigSelect) -> Vec<&SessionConfigSelectOption> {
    match &select.options {
        Choices::Ungrouped(o) => o.iter().collect(),
        Choices::Grouped(g) => g.iter().flat_map(|g| &g.options).collect(),
        _ => Vec::new(),
    }
}

fn login_required(e: &Error) -> bool {
    let standard = Error::auth_required();
    let rest = e.message.strip_prefix(&standard.message);
    e.code == standard.code && rest.is_some_and(|r| r.is_empty() || r == "." || r.starts_with(": "))
}

pub(super) fn failed(e: &Error, why: String) -> Failed {
    let login = login_required(e);
    let said = match &e.data {
        Some(Value::String(text)) => text.clone(),
        Some(Value::Object(fields)) => {
            let texts: Vec<_> = fields.values().filter_map(Value::as_str).collect();
            texts.join("\n")
        }
        _ => String::new(),
    };
    Failed {
        why: if login { e.message.clone() } else { why },
        said,
        login,
    }
}

pub(super) enum FromAgent {
    Answered(String, String),
    Update(Result<Box<SessionUpdate>, String>),
    Permission(Box<RequestPermissionRequest>, Asked),
    Prompt(u64, AcpResult<PromptResponse>),
    Config(Category, AcpResult<Vec<SessionConfigOption>>),
    Mode(AcpResult<String>),
}

pub(super) fn modes(state: &SessionModeState) -> Heard {
    let row = |m: &SessionMode| {
        let about = m.description.clone().unwrap_or_default();
        [m.id.to_string(), m.name.clone(), about]
    };
    Heard::Modes {
        mode: state.current_mode_id.to_string(),
        modes: state.available_modes.iter().map(row).collect(),
    }
}

pub(super) fn update(params: &Value) -> Result<Box<SessionUpdate>, String> {
    fn at<'a>(v: Option<&'a Value>, key: &str) -> Option<&'a str> {
        v.and_then(|v| v.get(key)).and_then(Value::as_str)
    }
    let u = params.get("update");
    let content = u.and_then(|u| u.get("content"));
    let chunk = at(u, "sessionUpdate") == Some("agent_message_chunk")
        && at(content, "type") == Some("text");
    if let Some(text) = at(content, "text").filter(|_| chunk) {
        let chunk = ContentChunk::new(text.into());
        return Ok(Box::new(SessionUpdate::AgentMessageChunk(chunk)));
    }
    let n = SessionNotification::parse_message("session/update", params);
    n.map(|n| Box::new(n.update)).map_err(|e| e.to_string())
}

pub(super) fn answered(record: &ModelUsed, params: &Value) -> Option<FromAgent> {
    let model = record.read(params.get("update")?)?.to_owned();
    let session = params.get("sessionId")?.as_str()?.to_owned();
    Some(FromAgent::Answered(session, model))
}

pub(super) fn wire<T: Serialize>(value: &T) -> String {
    serde_json::to_string(value)
        .unwrap_or_default()
        .trim_matches('"')
        .to_owned()
}

pub(super) async fn handshake(
    cx: &ConnectionTo<Agent>,
    auth: Option<&(String, Option<Meta>)>,
) -> AcpResult<AgentCapabilities> {
    let init = InitializeRequest::new(ProtocolVersion::V1)
        .client_info(Implementation::new("shed", shed_proto::VERSION));
    let caps = cx.send_request(init).block_task().await?.agent_capabilities;
    if let Some((method_id, meta)) = auth {
        let mut req = AuthenticateRequest::new(method_id.clone());
        if let Some(meta) = meta {
            req = req.meta(meta.clone());
        }
        cx.send_request(req).block_task().await?;
    }
    Ok(caps)
}

pub(super) fn answer(asked: Asked, id: Option<&str>) -> Result<(), String> {
    let outcome = match id {
        Some(id) => {
            RequestPermissionOutcome::Selected(SelectedPermissionOutcome::new(id.to_owned()))
        }
        None => RequestPermissionOutcome::Cancelled,
    };
    let answered = asked.respond(RequestPermissionResponse::new(outcome));
    answered.map_err(|e| e.to_string())
}

fn exit_code(call: &ToolCallUpdate) -> Option<i32> {
    let code = |v: &Value| v["exit_code"].as_i64();
    let terminal = call.meta.as_ref().and_then(|m| m.get("terminal_exit"));
    let code = call
        .fields
        .raw_output
        .as_ref()
        .and_then(code)
        .or_else(|| terminal.and_then(code));
    code.and_then(|c| i32::try_from(c).ok())
}

fn turn_tokens(usage: &PromptUsage) -> Option<Tokens> {
    let tokens = Tokens {
        input: usage.input_tokens,
        cache_read: usage.cached_read_tokens.unwrap_or_default(),
        cache_write: usage.cached_write_tokens.unwrap_or_default(),
        output: usage.output_tokens,
    };
    (tokens != Tokens::default()).then_some(tokens)
}

impl Acp {
    pub(super) fn hear(&mut self, m: FromAgent) -> Option<Heard> {
        Some(match m {
            FromAgent::Answered(session, model) if session == *self.id.0 => Heard::Answered(model),
            FromAgent::Update(Ok(u)) => return self.update(*u),
            FromAgent::Update(Err(why)) => Heard::Skipped(why),
            FromAgent::Permission(request, asked) => self.permission(*request, asked),
            FromAgent::Prompt(n, r) if self.prompts.remove(&n) => match r {
                Err(e) => Heard::TurnEnd {
                    stop: String::new(),
                    error: Some(failed(&e, e.message.clone())),
                    tokens: None,
                    meta: None,
                },
                Ok(r) => Heard::TurnEnd {
                    stop: wire(&r.stop_reason),
                    error: None,
                    tokens: r.usage.as_ref().and_then(turn_tokens),
                    meta: r.meta,
                },
            },
            FromAgent::Prompt(..) | FromAgent::Answered(..) => return None,
            FromAgent::Config(set, Ok(options)) => {
                self.launch.confirmed(&set, &options);
                self.models(&options)
            }
            FromAgent::Config(_, Err(e)) => Heard::Note(format!("shed: config: {e}")),
            FromAgent::Mode(Ok(mode)) => Heard::Mode(mode),
            FromAgent::Mode(Err(e)) => Heard::Note(format!("shed: set_mode: {e}")),
        })
    }

    pub(super) fn update(&mut self, u: SessionUpdate) -> Option<Heard> {
        let text = |c: ContentBlock| match c {
            ContentBlock::Text(t) => Some(t.text),
            _ => None,
        };
        Some(match u {
            SessionUpdate::AgentMessageChunk(c) => Heard::Text {
                text: text(c.content)?,
                parent: None,
            },
            SessionUpdate::ToolCall(call) => {
                return self.update(SessionUpdate::ToolCallUpdate(call.into()));
            }
            SessionUpdate::ToolCallUpdate(call) => Heard::Tool(Tool {
                exit_code: exit_code(&call),
                id: call.tool_call_id.to_string(),
                title: call.fields.title,
                kind: (call.fields.kind.map(|k| wire(&k))).filter(|k| k != "other"),
                status: call.fields.status.map(|s| wire(&s)),
                locations: (call.fields.locations.unwrap_or_default().into_iter())
                    .map(|l| l.path)
                    .collect(),
                raw_input: call.fields.raw_input,
                parent: None,
            }),
            SessionUpdate::Plan(plan) => {
                let entries = plan.entries.iter().map(serde_json::to_value);
                Heard::Plan {
                    entries: entries.collect::<Result<_, _>>().unwrap_or_default(),
                    parent: None,
                }
            }
            SessionUpdate::CurrentModeUpdate(m) => Heard::Mode(m.current_mode_id.to_string()),
            SessionUpdate::ConfigOptionUpdate(c) => {
                self.launch.moved(&c.config_options);
                self.models(&c.config_options)
            }
            SessionUpdate::UsageUpdate(u) => Heard::Usage(
                serde_json::to_value(u)
                    .and_then(serde_json::from_value)
                    .ok(),
            ),
            SessionUpdate::AvailableCommandsUpdate(u) => {
                let commands: Vec<_> = (u.available_commands.into_iter())
                    .map(|c| match c.input {
                        Some(AvailableCommandInput::Unstructured(i)) => {
                            [c.name, c.description, i.hint]
                        }
                        _ => [c.name, c.description, String::new()],
                    })
                    .collect();
                Heard::Session {
                    model: None,
                    models: None,
                    commands: Some(commands),
                }
            }
            _ => return None,
        })
    }

    pub(super) fn models(&mut self, options: &[SessionConfigOption]) -> Heard {
        if let Some((option, effort)) = select(options, &Category::ThoughtLevel) {
            self.launch.effort = Some(option.id.to_string());
            let effort = Heard::Effort(effort.current_value.to_string());
            self.notes.retain(|n| !matches!(n, Heard::Effort(_)));
            self.notes.push_front(effort);
        }
        let model = select(options, &Category::Model);
        let (model, models) = model
            .map(|(option, select)| {
                self.launch.model = Some(option.id.to_string());
                let pair = |c: &SessionConfigSelectOption| [c.value.to_string(), c.name.clone()];
                let models = choices(select).into_iter().map(pair).collect();
                (select.current_value.to_string(), models)
            })
            .unzip();
        Heard::Session {
            model,
            models,
            commands: None,
        }
    }

    pub(super) fn permission(&mut self, p: RequestPermissionRequest, asked: Asked) -> Heard {
        let id = asked.raw_id().to_string();
        let mut call = serde_json::to_value(&p.tool_call).ok();
        if let Some(Value::Object(fields)) = &mut call {
            fields.remove("content");
        }
        let options = (p.options.into_iter())
            .map(|o| ApprovalOption {
                id: o.option_id.to_string(),
                name: o.name,
                kind: wire(&o.kind),
            })
            .collect();
        self.asks.push_back((id.clone(), asked));
        Heard::Ask(Ask {
            id,
            title: p.tool_call.fields.title,
            tool_call: p.tool_call.tool_call_id.to_string(),
            options,
            call,
            parent: None,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_text_chunk_skips_the_sdk_parse_and_matches_it() {
        let params = |update: Value| json!({"sessionId": "s", "update": update});
        let text = params(json!({"sessionUpdate": "agent_message_chunk",
            "content": {"type": "text", "text": "hi"}}));
        let typed = SessionNotification::parse_message("session/update", &text).unwrap();
        assert_eq!(update(&text), Ok(Box::new(typed.update)));
        let image = params(json!({"sessionUpdate": "agent_message_chunk",
            "content": {"type": "image", "data": "", "mimeType": "image/png"}}));
        let Ok(image) = update(&image).map(|u| *u) else {
            panic!("an image chunk parses");
        };
        assert!(matches!(image, SessionUpdate::AgentMessageChunk(c)
            if matches!(c.content, ContentBlock::Image(_))));
        assert!(update(&params(json!({"sessionUpdate": "brand_new_kind"}))).is_err());
    }
}
