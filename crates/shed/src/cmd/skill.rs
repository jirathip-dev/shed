use std::path::PathBuf;

use anyhow::Context as _;
use shed_server::runner::ExitCode;
use shed_skills::{Folder, Limit, Name};

use crate::cx::{Cx, On};
use crate::{out, table};

pub const ON: On = On::No;

#[derive(clap::Args)]
#[command(subcommand_negates_reqs = true, args_conflicts_with_subcommands = true)]
pub struct Args {
    #[arg(long, required = true)]
    to: Option<PathBuf>,
    #[command(subcommand)]
    action: Option<Action>,
}

#[derive(clap::Subcommand)]
enum Action {
    Ls {
        #[arg(long)]
        from: Option<PathBuf>,
    },
    Read {
        name: String,
        #[arg(long)]
        from: Option<PathBuf>,
    },
}

fn folder(from: Option<PathBuf>) -> anyhow::Result<Folder> {
    match from {
        Some(path) => Ok(Folder::at(shed_server::host::at(path), Limit::CrossAgent)),
        None => Ok(Folder::of_repo(
            &shed_server::host::cwd().context("current directory")?,
        )?),
    }
}

pub fn run(cx: &Cx<'_>, Args { to, action }: Args) -> anyhow::Result<ExitCode> {
    match action {
        Some(Action::Ls { from }) => {
            let listing = folder(from)?.list()?;
            cx.print(&listing, || {
                let head = ["NAME".to_owned(), "DESCRIPTION".to_owned()];
                let rows = listing.skills.iter();
                let rows = rows.map(|s| vec![s.name.to_string(), s.description.clone()]);
                table::columns(&[vec![head.to_vec()], rows.collect()].concat())
            })?;
            for r in &listing.refused {
                out::err(format_args!("shed: {}: {}", r.path.display(), r.why));
            }
            Ok(if listing.refused.is_empty() {
                ExitCode::SUCCESS
            } else {
                ExitCode::FAILURE
            })
        }
        Some(Action::Read { name, from }) => {
            let skill = folder(from)?.read(&name.parse::<Name>()?)?;
            cx.print(&skill, || format!("{}\n", skill.body()))?;
            Ok(ExitCode::SUCCESS)
        }
        None => {
            let to = to.context("shed skill needs --to DIR, ls or read")?;
            let written = crate::skill::write(&to)?;
            cx.print(&written, || written.join("\n") + "\n")?;
            Ok(ExitCode::SUCCESS)
        }
    }
}
