use clap::Subcommand;
use shed_server::proto::{AgentInfo, AgentsParams, Method, SessionRecord, SessionsLsParams};
use shed_server::runner::ExitCode;
use shed_server::{agents, lane};

use crate::cx::{Cx, On};
use crate::out;

pub const ON: On = On::Link;

#[derive(clap::Args)]
pub struct Args {
    #[command(subcommand)]
    action: Option<Action>,
}

#[derive(Subcommand)]
enum Action {
    Add {
        id: String,
        #[arg(long, value_name = "SRC", default_value = agents::REGISTRY)]
        registry: String,
        #[arg(long)]
        update: bool,
    },
    Rm {
        id: String,
    },
    Sessions {
        id: String,
    },
}

pub fn run(cx: &Cx<'_>, args: Args) -> anyhow::Result<ExitCode> {
    let paths = cx.paths;
    let line = |a: &agents::Agent| format!("{} {} ({})\n", a.id, a.version, a.distribution);
    if cx.server.on.is_some() && args.action.is_some() {
        anyhow::bail!("--on takes only the agent list, not add, rm or sessions");
    }
    match args.action {
        None => {
            let list: Vec<AgentInfo> = match cx.server.on {
                Some(_) => {
                    let machine = cx.server.machine();
                    let params = AgentsParams { machine };
                    cx.server.connect(None)?.call(Method::Agents, &params)?
                }
                None => shed_server::providers::known(&paths.state, &paths.providers())?,
            };
            cx.print(&list, || {
                let shown = |i: &AgentInfo| {
                    [("name", &i.name), ("icon", &i.icon)]
                        .iter()
                        .filter_map(|(k, v)| Some(format!("  {k}={}", v.as_deref()?)))
                        .collect::<String>()
                };
                list.iter()
                    .filter_map(|i| Some((i, i.installed.as_ref()?)))
                    .map(|(i, a)| {
                        let (head, cmd) = (line(a), a.cmd.join(" "));
                        format!("{}  {cmd}{}", head.trim_end(), shown(i)) + "\n"
                    })
                    .collect()
            })
        }
        Some(Action::Add {
            id,
            registry,
            update,
        }) => {
            let agent = agents::add(&paths.state, &id, &registry, update, &|s| out::err(s))?;
            cx.print(&agent, || format!("installed {}", line(&agent)))
        }
        Some(Action::Rm { id }) => {
            let agent = agents::rm(&paths.state, &id)?;
            cx.print(&agent, || format!("removed {}", line(&agent)))
        }
        Some(Action::Sessions { id }) => {
            let only = SessionsLsParams {
                agent: Some(id),
                ..SessionsLsParams::default()
            };
            let list = lane::sessions::find(&paths.state, &only)?;
            cx.print(&list, || {
                let row = |s: &SessionRecord| {
                    let (id, updated, cwd) = (&s.id, s.updated, s.cwd.display());
                    format!("{id}  {updated}  {cwd}  {}\n", s.title)
                };
                list.iter().map(row).collect()
            })
        }
    }?;
    Ok(ExitCode::SUCCESS)
}
