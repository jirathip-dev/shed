use std::collections::{BTreeSet, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use agent_client_protocol::Agent;
use agent_client_protocol::v1::schema::{
    CancelNotification, ContentBlock, ForkSessionRequest, LoadSessionRequest, McpServer,
    NewSessionRequest, PromptCapabilities, PromptRequest, RequestPermissionResponse,
    SessionConfigOption, SessionConfigOptionCategory as Category, SessionConfigOptionValue,
    SessionId, SessionUpdate, SetSessionConfigOptionRequest, SetSessionModeRequest, TextContent,
};
use agent_client_protocol::v1::{ConnectionTo, Responder};
use serde_json::{Map, Value};
use shed_proto::{AnswerAction, Capabilities};
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender};

mod attach;
mod form;
mod output;
mod run;
#[cfg(test)]
mod tests;
mod wire;

pub use run::close;
pub(crate) use run::{Launch, run};
use shed_host::mcp::redacted;

use attach::attachment;
use wire::{FromAgent, answer, failed, handshake};

use crate::output::Tail;
use crate::{Driver, Failed, Heard, Opened, Start, Stop};

type AcpResult<T> = Result<T, agent_client_protocol::Error>;
type Asked = Responder<RequestPermissionResponse>;

pub(crate) struct Acp {
    cx: ConnectionTo<Agent>,
    back: UnboundedSender<FromAgent>,
    from: UnboundedReceiver<FromAgent>,
    stirred: Arc<AtomicBool>,
    pid: Option<i32>,
    id: SessionId,
    launch: Launch,
    can: PromptCapabilities,
    prompts: BTreeSet<u64>,
    next: u64,
    asks: VecDeque<(String, Asked)>,
    forms: Vec<form::Open>,
    takes: Arc<AtomicBool>,
    notes: VecDeque<Heard>,
    outputs: VecDeque<(String, Tail)>,
}

impl Acp {
    fn check_servers(&self, http: bool, sse: bool) -> Result<(), String> {
        if let Some(file) = &self.launch.seen {
            crate::tools::seen(file, http, sse);
        }
        for server in &self.launch.mcp {
            let (kind, name) = match server {
                McpServer::Http(h) if !http => ("http", &h.name),
                McpServer::Sse(h) if !sse => ("sse", &h.name),
                _ => continue,
            };
            return Err(format!(
                "MCP server {name}: the agent takes no {kind} servers (mcpCapabilities)"
            ));
        }
        Ok(())
    }

    fn blocks(&self, text: &str, files: &[PathBuf]) -> Vec<ContentBlock> {
        let files = files.iter().map(|f| attachment(f, &self.can));
        std::iter::once(ContentBlock::Text(TextContent::new(text)))
            .chain(files)
            .collect()
    }

    fn discard_history(&mut self) {
        while let Ok(m) = self.from.try_recv() {
            let effort = self.launch.session_effort.clone();
            let held = self.hear(m);
            self.launch.session_effort = effort;
            let history = |h: &Heard| {
                use Heard::{Answered, Plan, Text, Tool};
                matches!(h, Text { .. } | Tool(_) | Plan { .. } | Answered(_))
            };
            self.notes.extend(held.filter(|h| !history(h)));
        }
    }

    async fn pick(
        &mut self,
        options: &mut Vec<SessionConfigOption>,
        (what, of, value): (&str, Category, String),
    ) -> Result<(), Failed> {
        let Some((option, select)) = wire::select(options, &of) else {
            let none = format!("the agent offers no {what} option to set {value} in");
            return Err(none.into());
        };
        if select.current_value.to_string() == value {
            return Ok(());
        }
        let listed: Vec<String> = (wire::choices(select).iter())
            .map(|c| c.value.to_string())
            .collect();
        if !listed.contains(&value) {
            let listed = listed.join(", ");
            return Err(format!("the agent lists no {what} {value}; it lists {listed}").into());
        }
        let refused = |e: String| Failed::from(format!("agent refused {what}: {e}"));
        self.config(of, option.id.to_string(), &value)
            .map_err(refused)?;
        let cx = self.cx.clone();
        let mut told = None;
        loop {
            let m = tokio::select! {
                biased;
                m = self.from.recv() => m,
                () = cx.incoming_closed() => None,
            };
            match m {
                None => return Err(refused("the agent closed its stdout".to_owned())),
                Some(FromAgent::Config(_, Ok(set))) => {
                    *options = set;
                    return Ok(());
                }
                Some(FromAgent::Config(_, Err(e))) => {
                    *options = told.unwrap_or_else(|| std::mem::take(options));
                    return Err(failed(&e, format!("agent refused {what}: {e}")));
                }
                Some(FromAgent::Update(Ok(u))) => match *u {
                    SessionUpdate::ConfigOptionUpdate(c) => told = Some(c.config_options),
                    u => {
                        let held = self.update(u);
                        self.notes.extend(held);
                    }
                },
                Some(m) => {
                    let held = self.hear(m);
                    self.notes.extend(held);
                }
            }
        }
    }

    async fn picked(
        &mut self,
        mut options: Vec<SessionConfigOption>,
        resumed: bool,
    ) -> Result<Vec<SessionConfigOption>, Failed> {
        let again = !resumed || self.launch.on_vm();
        let in_args = self.launch.effort_in_args;
        let model = self.launch.session_model.clone().filter(|_| again);
        let effort = self.launch.session_effort.clone();
        let effort = effort.filter(|_| again || in_args);
        let picks = [
            ("model", Category::Model, model, false),
            ("effort", Category::ThoughtLevel, effort, in_args),
        ];
        for (what, of, value, in_args) in picks {
            let Some(value) = value else { continue };
            if in_args && wire::select(&options, &of).is_none() {
                continue;
            }
            match self.pick(&mut options, (what, of.clone(), value)).await {
                Err(Failed { why, .. })
                    if (resumed || in_args) && !self.cx.is_incoming_closed() =>
                {
                    let kept = format!("shed: the session goes on without its {what} pick: {why}");
                    self.notes.push_back(Heard::Note(kept));
                    self.launch.refused(&of, &options);
                }
                done => done?,
            }
        }
        Ok(options)
    }

    fn config(&mut self, set: Category, option: String, value: &str) -> Result<(), String> {
        let value = SessionConfigOptionValue::value_id(value.to_owned());
        let request = SetSessionConfigOptionRequest::new(self.id.clone(), option, value);
        let back = self.back.clone();
        self.cx
            .send_request(request)
            .on_receiving_result(async move |r| {
                back.send(FromAgent::Config(set, r.map(|r| r.config_options)))
                    .ok();
                Ok(())
            })
            .map_err(|e| e.to_string())
    }
}

impl Driver for Acp {
    const NAME: &'static str = "acp";

    async fn open(&mut self, cwd: &Path, start: &Start) -> Result<Opened, Failed> {
        let cx = self.cx.clone();
        let refused = |e| {
            if cx.is_incoming_closed() {
                Failed::from("the agent closed its stdout".to_owned())
            } else {
                failed(&e, format!("agent refused: {e}"))
            }
        };
        let (agent, steer) = handshake(&cx, self.launch.auth.as_ref(), self.launch.questions)
            .await
            .map_err(refused)?;
        self.can = agent.prompt_capabilities.clone();
        let can = &agent.mcp_capabilities;
        self.check_servers(can.http, can.sse)?;
        let (mcp, meta) = (self.launch.mcp.clone(), self.launch.meta.clone());
        let fork = agent.session_capabilities.fork.is_some();
        let (options, modes) = match (start, self.launch.fork.take()) {
            (Start { resumed: true, .. }, _) if !agent.load_session => {
                return Err(
                    "the agent cannot resume a session (capability resume: no loadSession)"
                        .to_owned()
                        .into(),
                );
            }
            (
                Start {
                    resumed: true,
                    session,
                    ..
                },
                _,
            ) => {
                self.id = SessionId::new(session.clone());
                let load = LoadSessionRequest::new(self.id.clone(), cwd)
                    .mcp_servers(mcp)
                    .meta(meta);
                let loaded = cx.send_request(load).block_task().await.map_err(refused)?;
                self.discard_history();
                (loaded.config_options, loaded.modes)
            }
            (_, Some(source)) => {
                if !fork {
                    return Err("the agent does not advertise session/fork"
                        .to_owned()
                        .into());
                }
                let parent = SessionId::new(source);
                let request = ForkSessionRequest::new(parent.clone(), cwd)
                    .mcp_servers(mcp)
                    .meta(meta);
                let child = cx
                    .send_request(request)
                    .block_task()
                    .await
                    .map_err(refused)?;
                if child.session_id == parent || child.session_id.to_string().trim().is_empty() {
                    return Err("session/fork did not return a distinct child"
                        .to_owned()
                        .into());
                }
                self.id = child.session_id;
                self.discard_history();
                (child.config_options, child.modes)
            }
            (_, None) => {
                let new = NewSessionRequest::new(cwd).mcp_servers(mcp).meta(meta);
                let new = cx.send_request(new).block_task().await.map_err(refused)?;
                self.id = new.session_id;
                (new.config_options, new.modes)
            }
        };
        self.notes.extend(modes.as_ref().map(wire::modes));
        let options = options.unwrap_or_default();
        let options = self.picked(options, start.resumed).await?;
        let session = self.models(&options);
        let prompts = &agent.prompt_capabilities;
        let capabilities = Capabilities {
            images: Some(prompts.image),
            audio: Some(prompts.audio),
            embedded_context: Some(prompts.embedded_context),
            resume: Some(agent.load_session),
            fork: Some(fork),
            close: Some(agent.session_capabilities.close.is_some()),
            steer,
            mode: Some(modes.is_some()),
            model: Some(self.launch.model.is_some()),
            effort: self.launch.effort.is_some().then_some(true),
            mcp_http: Some(agent.mcp_capabilities.http),
            mcp_sse: Some(agent.mcp_capabilities.sse),
            ..Capabilities::default()
        };
        self.takes.store(self.launch.questions, Ordering::SeqCst);
        Ok(Opened {
            id: self.id.to_string(),
            resumable: agent.load_session,
            mcp: redacted(&self.launch.mcp),
            session,
            capabilities,
            pid: self.pid,
            stirred: Arc::clone(&self.stirred),
        })
    }

    async fn heard(&mut self) -> Option<Heard> {
        loop {
            if let Some(held) = self.notes.pop_front() {
                return Some(held);
            }
            let m = self.from.recv().await?;
            if let Some(heard) = self.hear(m) {
                return Some(heard);
            }
        }
    }

    fn gone(&self) -> impl Future<Output = ()> + 'static {
        let cx = self.cx.clone();
        async move { cx.incoming_closed().await }
    }

    fn prompt(&mut self, text: &str, files: &[PathBuf]) -> Result<(), String> {
        let blocks = self.blocks(text, files);
        let (n, back) = (self.next, self.back.clone());
        self.next += 1;
        self.cx
            .send_request(PromptRequest::new(self.id.clone(), blocks))
            .on_receiving_result(async move |r| {
                back.send(FromAgent::Prompt(n, r)).ok();
                Ok(())
            })
            .map_err(|e| e.to_string())?;
        self.prompts.insert(n);
        self.notes.push_back(Heard::Prompted);
        Ok(())
    }

    fn steer(&mut self, n: u64, text: &str, files: &[PathBuf]) -> Result<(), String> {
        let message = wire::steering(&self.id, &self.blocks(text, files));
        let back = self.back.clone();
        self.cx
            .send_request(message.map_err(|e| e.to_string())?)
            .on_receiving_result(async move |r| {
                back.send(FromAgent::Steered(n, r)).ok();
                Ok(())
            })
            .map_err(|e| e.to_string())
    }

    fn cancel(&mut self) -> Result<Stop, String> {
        if !self.prompts.is_empty() {
            let cancel = CancelNotification::new(self.id.clone());
            self.cx
                .send_notification(cancel)
                .map_err(|e| e.to_string())?;
        }
        while let Some((_, asked)) = self.asks.pop_front() {
            answer(asked, None)?;
        }
        self.close_forms()?;
        Ok(Stop::No)
    }

    fn model(&mut self, model: &str) -> Result<Stop, String> {
        let Some(option) = self.launch.model.clone() else {
            let none = "shed: the agent offers no models (capability model)".to_owned();
            self.notes.push_back(Heard::Note(none));
            return Ok(Stop::No);
        };
        self.config(Category::Model, option, model)
            .map(|()| Stop::No)
    }

    fn mode(&mut self, mode: &str) -> Result<(), String> {
        let set = SetSessionModeRequest::new(self.id.clone(), mode.to_owned());
        let (back, mode) = (self.back.clone(), mode.to_owned());
        self.cx
            .send_request(set)
            .on_receiving_result(async move |r| {
                back.send(FromAgent::Mode(r.map(|_| mode))).ok();
                Ok(())
            })
            .map_err(|e| e.to_string())
    }

    fn effort(&mut self, effort: &str) -> Result<(), String> {
        match self.launch.effort.clone() {
            Some(option) => self.config(Category::ThoughtLevel, option, effort),
            None => Ok(()),
        }
    }

    fn approve(&mut self, request: &str, option: Option<&str>) -> Result<(), String> {
        let at = self.asks.iter().position(|a| a.0 == request);
        match at.and_then(|at| self.asks.remove(at)) {
            Some((_, asked)) => answer(asked, option),
            None => Ok(()),
        }
    }

    fn answer(
        &mut self,
        request: &str,
        action: AnswerAction,
        content: Map<String, Value>,
    ) -> Result<(), String> {
        self.close_form(request, action, content)
    }

    fn forget(&mut self) {
        self.prompts.clear();
    }
}
