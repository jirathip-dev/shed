use super::form::Form;
use super::wire::{FromAgent, answered, current, handshake, update};
use super::{Acp, AcpResult};
use crate::{Error, Failed};
use agent_client_protocol::v1::ConnectionTo;
use agent_client_protocol::v1::schema::{
    AgentCapabilities, CloseSessionRequest, McpServer, Meta, PromptCapabilities,
    RequestPermissionRequest, SessionConfigOption, SessionConfigOptionCategory as Category,
    SessionId, SessionNotification,
};
use agent_client_protocol::{Agent, JsonRpcMessage as _, Lines, UntypedMessage};
use futures::{sink, stream};
use shed_core::runner::{Input, Outlet, Piped};
use shed_host::lane::order::Order;
use shed_host::mcp::mcp_servers;
use shed_proto::{CommandOutput, DriverKind, ModelUsed, Provider, TerminalInfo};
use std::collections::{BTreeSet, VecDeque};
use std::io;
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;
use tokio::io::{AsyncBufReadExt as _, AsyncRead, AsyncWrite, AsyncWriteExt as _, BufReader};
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender, unbounded_channel};

#[derive(Default)]
pub(crate) struct Launch {
    pub(super) fork: Option<String>,
    pub(super) mcp: Vec<McpServer>,
    pub(super) meta: Option<Meta>,
    pub(super) model: Option<String>,
    pub(super) effort: Option<String>,
    pub(super) session_model: Option<String>,
    pub(super) session_effort: Option<String>,
    pub(super) effort_in_args: bool,
    pub(super) model_used: Option<ModelUsed>,
    pub(super) command_output: CommandOutput,
    pub(crate) picks: Vec<(String, String)>,
    pub(super) wrap: Vec<String>,
    pub(super) seen: Option<std::path::PathBuf>,
    pub(crate) account: shed_accounts::env::Injected,
    pub(crate) auth: Option<(String, Option<Meta>)>,
    pub(crate) first: String,
    pub(super) questions: bool,
    pub(super) asked: u64,
}

impl Launch {
    pub(crate) fn new(order: &Order, rules: &Provider) -> Result<Self, Error> {
        let (model, effort) = (order.run.model.as_deref(), order.run.effort.as_deref());
        let picked = rules
            .pick(DriverKind::Acp, model, effort)
            .map_err(Error::Acp)?;
        Ok(Self {
            fork: order.run.fork.clone(),
            session_model: picked.session_model,
            session_effort: picked.session_effort,
            effort_in_args: !rules.effort_args.is_empty(),
            model_used: rules.model_used.clone(),
            command_output: rules.command_output.clone().unwrap_or_default(),
            picks: picked.env,
            mcp: mcp_servers(&order.run.mcp_servers).map_err(Error::Acp)?,
            meta: order.run.meta.clone(),
            wrap: order.wrap.clone(),
            questions: order.run.questions,
            seen: (order.run.acp.as_deref())
                .and_then(|id| crate::tools::handshake(&order.state, id)),
            ..Self::default()
        })
    }

    pub(super) fn on_vm(&self) -> bool {
        !self.first.is_empty()
    }

    pub(crate) fn restarted(&mut self, effort: Option<&String>) {
        if self.effort_in_args {
            self.session_effort = effort.cloned();
        }
    }

    pub(super) fn moved(&mut self, options: &[SessionConfigOption]) {
        let effort = current(options, &Category::ThoughtLevel);
        self.session_effort = self.session_effort.take().and(effort);
    }

    pub(super) fn refused(&mut self, pick: &Category, options: &[SessionConfigOption]) {
        let kept = if *pick == Category::ThoughtLevel {
            &mut self.session_effort
        } else {
            &mut self.session_model
        };
        *kept = current(options, pick);
    }

    pub(super) fn confirmed(&mut self, set: &Category, options: &[SessionConfigOption]) {
        if *set == Category::ThoughtLevel {
            self.session_effort = current(options, &Category::ThoughtLevel);
            return;
        }
        self.moved(options);
        let Some(model) = current(options, &Category::Model) else {
            return;
        };
        if self.picks.is_empty() {
            self.session_model = Some(model);
        } else {
            for (_, value) in &mut self.picks {
                model.clone_into(value);
            }
        }
    }
}

pub(super) async fn talk<T>(
    stdin: impl AsyncWrite + Send + Unpin + 'static,
    stdout: impl AsyncRead + Send + Unpin + 'static,
    stderr: impl AsyncRead + Send + Unpin + 'static,
    pid: Option<i32>,
    launch: &mut Launch,
    main: impl AsyncFnOnce(&mut Acp) -> Result<T, Failed>,
) -> Result<T, Error> {
    let used = launch.model_used.clone();
    let takes = Arc::<AtomicBool>::default();
    connect(
        stdin,
        stdout,
        stderr,
        (used, Arc::clone(&takes)),
        async |cx, back, from, stirred| {
            let mut acp = Acp {
                cx,
                back,
                from,
                stirred,
                pid,
                id: SessionId::new(""),
                launch: std::mem::take(launch),
                can: PromptCapabilities::default(),
                prompts: BTreeSet::new(),
                next: 0,
                asks: VecDeque::new(),
                forms: Vec::new(),
                takes,
                notes: VecDeque::new(),
                outputs: VecDeque::new(),
            };
            let done = main(&mut acp).await;
            *launch = acp.launch;
            Ok(done)
        },
    )
    .await?
    .map_err(Error::from)
}

pub(crate) async fn run<T>(
    cmd: &[String],
    cwd: &Path,
    launch: &mut Launch,
    main: impl AsyncFnOnce(&mut Acp) -> Result<T, Failed>,
) -> Result<(Piped, T), Error> {
    let (child, mut stdin, stdout, stderr) = start(cmd, cwd, (&launch.account, &launch.wrap))?;
    stdin.write_all(launch.first.as_bytes()).await.ok();
    let pid = child.id().and_then(|p| i32::try_from(p).ok());
    let done = Box::pin(talk(stdin, stdout, stderr, pid, launch, main)).await?;
    Ok((child, done))
}

pub(super) async fn connect<T>(
    stdin: impl AsyncWrite + Send + Unpin + 'static,
    stdout: impl AsyncRead + Send + Unpin + 'static,
    stderr: impl AsyncRead + Send + Unpin + 'static,
    (used, takes): (Option<ModelUsed>, Arc<AtomicBool>),
    main: impl AsyncFnOnce(
        ConnectionTo<Agent>,
        UnboundedSender<FromAgent>,
        UnboundedReceiver<FromAgent>,
        Arc<AtomicBool>,
    ) -> AcpResult<T>,
) -> Result<T, Error> {
    let stirred = Arc::new(AtomicBool::new(false));
    let lines = (BufReader::new(stdout).lines(), stirred.clone());
    let incoming = stream::unfold(lines, async |(mut lines, stirred)| {
        let line = lines.next_line().await.transpose()?;
        stirred.store(true, Ordering::Relaxed);
        Some((line, (lines, stirred)))
    });
    crate::echo(stderr, stirred.clone());
    let outgoing = sink::unfold(stdin, async |mut stdin, line: String| {
        stdin.write_all(line.as_bytes()).await?;
        stdin.write_all(b"\n").await?;
        stdin.flush().await?;
        Ok::<_, io::Error>(stdin)
    });
    let (back, from_agent) = unbounded_channel();
    let (updates, asks, forms) = (back.clone(), back.clone(), back.clone());
    agent_client_protocol::Client
        .v1()
        .name("shed")
        .on_receive_notification(
            async move |n: UntypedMessage, _| {
                if SessionNotification::matches_method(n.method()) {
                    let model = used.as_ref().and_then(|r| answered(r, n.params()));
                    if let Some(model) = model {
                        updates.send(model).ok();
                    }
                    updates.send(FromAgent::Update(update(n.params()))).ok();
                }
                Ok(())
            },
            agent_client_protocol::on_receive_notification!(),
        )
        .on_receive_request(
            async move |r: RequestPermissionRequest, asked, _| {
                asks.send(FromAgent::Permission(Box::new(r), asked)).ok();
                Ok(())
            },
            agent_client_protocol::on_receive_request!(),
        )
        .on_receive_request(
            async move |form: Form, asked, _| {
                if !takes.load(Ordering::SeqCst) {
                    return asked
                        .respond_with_error(agent_client_protocol::Error::method_not_found());
                }
                forms.send(FromAgent::Form(form.0, asked)).ok();
                Ok(())
            },
            agent_client_protocol::on_receive_request!(),
        )
        .connect_with(
            Lines::new(Box::pin(outgoing), Box::pin(incoming)),
            async move |cx| main(cx, back, from_agent, stirred).await,
        )
        .await
        .map_err(|e| Error::Acp(e.to_string()))
}

pub(super) fn start(
    cmd: &[String],
    cwd: &Path,
    (account, wrap): (&shed_accounts::env::Injected, &[String]),
) -> Result<(Piped, Input, Outlet, Outlet), Error> {
    let (program, args) = cmd
        .split_first()
        .ok_or_else(|| Error::Acp("empty agent command".to_owned()))?;
    let mut child = shed_host::lane::launch::agent(program, args, cwd, account, wrap)
        .map_err(|e| Error::Acp(format!("{program}: {e}")))?;
    let (Some(stdin), Some(stdout), Some(stderr)) =
        (child.stdin.take(), child.stdout.take(), child.stderr.take())
    else {
        return Err(Error::Acp("the agent's stdio is not piped".to_owned()));
    };
    Ok((child, stdin, stdout, stderr))
}

pub(super) fn oneshot<T>(
    cmd: &[String],
    cwd: &Path,
    act: impl AsyncFnOnce(ConnectionTo<Agent>, AgentCapabilities) -> AcpResult<T>,
) -> Result<T, Error> {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?;
    runtime.block_on(async {
        let none = shed_accounts::env::Injected::default();
        let (child, stdin, stdout, stderr) = start(cmd, cwd, (&none, &[]))?;
        let talk = connect(
            stdin,
            stdout,
            stderr,
            <_>::default(),
            async |cx, _, _, _| {
                let (can, _) = handshake(&cx, None, false).await?;
                act(cx, can).await
            },
        );
        let done = shed_core::clock::timeout(Duration::from_secs(30), talk).await;
        crate::stop(child);
        done.map_err(|_| Error::Acp("the agent did not answer within 30 s".to_owned()))?
    })
}

/// Closes the ACP session of the gone terminal `info`, when its agent can.
pub fn close(info: &TerminalInfo) -> Result<(), Error> {
    let id = (info.session.as_ref())
        .filter(|s| s.driver != "stream" && !shed_host::cloud::on_vm(info))
        .map(|s| s.id.clone());
    let Some(id) = id.filter(|id| !id.is_empty() && info.acp.is_some()) else {
        return Ok(());
    };
    let cmd = info.cmd.iter().skip_while(|a| *a != "--").skip(1);
    let cmd: Vec<String> = cmd.cloned().collect();
    oneshot(&cmd, &info.cwd, async |cx, can| {
        if can.session_capabilities.close.is_some() {
            let close = CloseSessionRequest::new(id);
            cx.send_request(close).block_task().await?;
        }
        Ok(())
    })
}
