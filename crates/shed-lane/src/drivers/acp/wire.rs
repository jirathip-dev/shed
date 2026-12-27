use super::output::exit_code;
use super::{Acp, AcpResult, Asked};
use crate::steer::Steered;
use crate::{Ask, Failed, Heard, Tool};
use agent_client_protocol::schema::ProtocolVersion;
use agent_client_protocol::v1::schema::{
    AgentCapabilities, AuthenticateRequest, AvailableCommandInput, ClientCapabilities,
    ContentBlock, ContentChunk, ElicitationCapabilities, ElicitationFormCapabilities,
    Implementation, InitializeRequest, Meta, PromptResponse, RequestPermissionOutcome,
    RequestPermissionRequest, RequestPermissionResponse, SelectedPermissionOutcome,
    SessionConfigKind as Kind, SessionConfigOption, SessionConfigOptionCategory as Category,
    SessionConfigSelect, SessionConfigSelectOption, SessionConfigSelectOptions as Choices,
    SessionId, SessionMode, SessionModeState, SessionNotification, SessionUpdate,
    Usage as PromptUsage,
};
use agent_client_protocol::v1::{ConnectionTo, Responder};
use agent_client_protocol::{Agent, Error, JsonRpcMessage as _, UntypedMessage};
use serde::Serialize;
use serde_json::{Map, Value, json};
use shed_proto::{AnswerAction, ApprovalOption, ModelUsed, Tokens};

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

fn texts<'v>(data: &'v Value, found: &mut Vec<&'v str>) {
    match data {
        Value::String(text) => found.push(text),
        Value::Array(items) => items.iter().for_each(|v| texts(v, found)),
        Value::Object(fields) => fields.values().for_each(|v| texts(v, found)),
        _ => {}
    }
}

fn shown(data: &Value) -> String {
    match data {
        Value::String(text) => text.clone(),
        Value::Object(fields) => {
            let texts: Vec<_> = fields.values().filter_map(Value::as_str).collect();
            texts.join("\n")
        }
        _ => String::new(),
    }
}

pub(super) fn failed(e: &Error, why: String) -> Failed {
    let login = login_required(e);
    let mut nested = Vec::new();
    if let Some(data) = &e.data {
        texts(data, &mut nested);
    }
    let data = e.data.as_ref().map(shown);
    Failed {
        why: if login { e.message.clone() } else { why },
        said: [e.message.clone(), data.unwrap_or_default()],
        nested: nested.join("\n"),
        login,
        reply: false,
    }
}

pub(super) enum FromAgent {
    Answered(String, String),
    Update(Result<Box<SessionUpdate>, String>),
    Permission(Box<RequestPermissionRequest>, Asked),
    Form(Value, Responder<Value>),
    Withdrawn(String),
    Prompt(u64, AcpResult<PromptResponse>),
    Config(Category, AcpResult<Vec<SessionConfigOption>>),
    Mode(AcpResult<String>),
    Steered(u64, AcpResult<Value>),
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
    questions: bool,
) -> AcpResult<(AgentCapabilities, Option<bool>)> {
    let mut init = InitializeRequest::new(ProtocolVersion::V1)
        .client_info(Implementation::new("shed", shed_proto::VERSION));
    if questions {
        let form = ElicitationCapabilities::new().form(ElicitationFormCapabilities::new());
        init = init.client_capabilities(ClientCapabilities::new().elicitation(form));
    }
    let agent = cx.send_request(init).block_task().await?;
    let steering = agent.meta.as_ref().and_then(|m| m.get("steering"));
    let steer = steering.and_then(|s| s.get("supported")?.as_bool());
    if let Some((method_id, meta)) = auth {
        let mut req = AuthenticateRequest::new(method_id.clone());
        if let Some(meta) = meta {
            req = req.meta(meta.clone());
        }
        cx.send_request(req).block_task().await?;
    }
    Ok((agent.agent_capabilities, steer))
}

pub(super) fn steering(id: &SessionId, prompt: &[ContentBlock]) -> AcpResult<UntypedMessage> {
    let params = json!({"sessionId": id, "prompt": prompt,
        "_meta": {"steering": {"idleBehavior": "promptRequired"}}});
    UntypedMessage::new("_session/steering", params)
}

fn steered(answer: AcpResult<Value>) -> Steered {
    let answer = match answer {
        Ok(answer) => answer,
        Err(e) => {
            let why = e.message;
            let said = e.data.as_ref().map(shown);
            let said = said.filter(|s| !s.is_empty() && !why.contains(s.as_str()));
            return Steered::Failed(said.map_or(why.clone(), |s| format!("{why}: {s}")));
        }
    };
    match answer.get("outcome").and_then(Value::as_str) {
        Some("injected") => Steered::Joined,
        Some("promptRequired") => Steered::Idle,
        Some("startedNewTurn") => Steered::Failed(
            "the agent started a turn of its own with it, which shed did not ask for and does not follow"
                .to_owned(),
        ),
        Some("failed") => Steered::Failed("the agent did not take the message".to_owned()),
        _ => Steered::Failed(format!(
            "the agent gave an answer shed does not know: {answer}"
        )),
    }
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
            FromAgent::Form(params, asked) => self.form(&params, asked),
            FromAgent::Withdrawn(id) => {
                let closed = self.close_form(&id, AnswerAction::Cancel, Map::new());
                closed.map_or_else(Heard::Note, |()| Heard::Withdrawn(id))
            }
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
            FromAgent::Steered(n, answer) => Heard::Steered(n, steered(answer)),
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
            SessionUpdate::ToolCallUpdate(call) => {
                let printed = self.printed(&call);
                if printed.only {
                    return None;
                }
                Heard::Tool(Tool {
                    exit_code: exit_code(&call).or(printed.code),
                    output: printed.output,
                    id: call.tool_call_id.to_string(),
                    title: call.fields.title,
                    kind: (call.fields.kind.map(|k| wire(&k))).filter(|k| k != "other"),
                    status: call.fields.status.map(|s| wire(&s)),
                    locations: (call.fields.locations.unwrap_or_default().into_iter())
                        .map(|l| l.path)
                        .collect(),
                    raw_input: call.fields.raw_input,
                    parent: None,
                })
            }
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

    #[test]
    fn only_a_message_handed_back_or_joined_is_not_failed() {
        let said = |outcome: &str| steered(Ok(json!({"outcome": outcome})));
        assert_eq!(said("injected"), Steered::Joined);
        assert_eq!(said("promptRequired"), Steered::Idle);
        for (outcome, why) in [
            ("startedNewTurn", "a turn of its own"),
            ("failed", "did not take"),
            ("brandNew", "does not know: {\"outcome\":\"brandNew\"}"),
        ] {
            let Steered::Failed(told) = said(outcome) else {
                panic!("{outcome} is failed");
            };
            assert!(told.contains(why), "{told}");
        }
    }

    #[test]
    fn a_failed_steer_tells_the_top_of_the_errors_data_and_a_turn_reads_all_of_it() {
        let nested = json!({"requestHeaders": {"x-test": "NESTED"}});
        let ended = "the session has ended";
        for (data, told) in [
            (
                json!({"message": ended, "debug": nested}),
                "Internal error: the session has ended",
            ),
            (json!(ended), "Internal error: the session has ended"),
            (json!([ended, nested]), "Internal error"),
            (json!({ "debug": nested }), "Internal error"),
        ] {
            let e = Error::new(-32603, "Internal error").data(data);
            let read = failed(&e, e.message.clone());
            assert!(!read.said.concat().contains("NESTED"));
            assert_eq!(read.nested.contains("NESTED"), e.data != Some(json!(ended)));
            assert_eq!(steered(Err(e)), Steered::Failed(told.to_owned()));
        }
    }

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
