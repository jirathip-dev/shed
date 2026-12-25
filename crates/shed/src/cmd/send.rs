use std::io::Read as _;

use anyhow::{Context as _, bail};
use serde_json::json;
use shed_client::proto::{
    Event, EventKind, EventsParams, Input, Method, SendParams, SteerOutcome, frame,
};
use shed_client::{Calls as _, Conn, Streamed};
use shed_host::runner::ExitCode;

use crate::cx::{Cx, On};

pub const ON: On = On::Link;

#[derive(clap::Args)]
pub struct Args {
    name: String,
    text: String,
    #[arg(long)]
    no_enter: bool,
    #[arg(long)]
    no_paste: bool,
    #[arg(long, value_name = "SECONDS")]
    draft_wait: Option<u64>,
    #[arg(long)]
    steer: bool,
}

pub fn run(cx: &Cx<'_>, args: Args) -> anyhow::Result<ExitCode> {
    let mut params = SendParams {
        name: cx.server.name(args.name),
        text: args.text,
        no_enter: args.no_enter,
        no_paste: args.no_paste,
        draft_wait: args.draft_wait,
        steer: args.steer,
        ..SendParams::default()
    };
    let client = cx.server.connect(None)?;
    if args.steer {
        params.text = frame(&Input::Prompt(params.text));
        return steer(cx, &client, params);
    }
    if client.get(&params.name)?.acp.is_some() {
        client.prompt_within(&params.name, &params.text, params.draft_wait)?;
    } else {
        client.send(&params)?;
    }
    cx.print(&json!({}), String::new)?;
    Ok(ExitCode::SUCCESS)
}

fn steer(cx: &Cx<'_>, client: &Conn, mut params: SendParams) -> anyhow::Result<ExitCode> {
    let session = client.get(&params.name)?.session;
    if session.is_none_or(|s| s.capabilities.steer != Some(true)) {
        let name = &params.name;
        bail!(
            "{name} does not say it takes a message into a running turn (capability steer), so nothing was \
             sent: its agent cannot, its session is not ready, or its server is older than this client"
        );
    }
    let mut bytes = [0u8; 8];
    let random = std::fs::File::open("/dev/urandom").and_then(|mut f| f.read_exact(&mut bytes));
    random.context("/dev/urandom")?;
    let ours = Some(format!("cli-{:016x}", u64::from_be_bytes(bytes)));
    params.id.clone_from(&ours);
    let events = cx.server.connect(None)?;
    let events = events.stream::<_, Event>(Method::Events, &EventsParams::default())?;
    client.send(&params)?;
    let name = &params.name;
    for event in events {
        let Event { name: of, kind, .. } = match event {
            Streamed::Item(event) => event,
            Streamed::Lagged(_) => break,
            _ => continue,
        };
        match kind {
            EventKind::Steer {
                id,
                outcome,
                reason,
                ..
            } if id == ours => {
                let said = match outcome {
                    SteerOutcome::Joined => "joined the running turn",
                    SteerOutcome::NewTurn => "started a new turn",
                    SteerOutcome::Failed => {
                        let why = reason.unwrap_or_default();
                        bail!("{name}: the message was not delivered: {why}");
                    }
                };
                let sent = json!({"outcome": outcome});
                cx.print(&sent, || format!("{name} {said}\n"))?;
                return Ok(ExitCode::SUCCESS);
            }
            EventKind::Exited { .. } | EventKind::Killed if of == *name => {
                bail!("{name} ended before it said what became of the message");
            }
            _ => {}
        }
    }
    bail!("lost the events before {name} said what became of the message; its `steer` event has it")
}
