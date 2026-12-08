use std::fmt::Write as _;

use clap::Subcommand;
use shed_client::Calls as _;
use shed_server::proto::{ModelsParams, SeenModels};
use shed_server::runner::ExitCode;

use crate::cx::{Cx, On};

pub const ON: On = On::No;

#[derive(clap::Args)]
pub struct Args {
    #[command(subcommand)]
    action: Action,
}

#[derive(Subcommand)]
enum Action {
    Ls {
        #[arg(long)]
        agent: Option<String>,
        #[arg(long)]
        account: Option<String>,
    },
}

fn table(list: &[SeenModels]) -> String {
    let mut out = String::from("AGENT  ACCOUNT  AGE  MODELS\n");
    for s in list {
        let ids: Vec<_> = s.models.iter().map(|[id, _]| id.as_str()).collect();
        let (agent, account, age) = (&s.agent, &s.account, s.age_secs);
        writeln!(out, "{agent}  {account}  {age}s  {}", ids.join(",")).ok();
    }
    out
}

pub fn run(cx: &Cx<'_>, args: Args) -> anyhow::Result<ExitCode> {
    let Action::Ls { agent, account } = args.action;
    let list = cx.server.connect(None)?.models(&ModelsParams { agent, account })?;
    cx.print(&list, || table(&list))?;
    Ok(ExitCode::SUCCESS)
}
