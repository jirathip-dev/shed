use std::path::PathBuf;

use clap::Subcommand;
use shed_host::proto::{
    FindParams, FindResult, GrepParams, GrepResult, Method, OutlineParams, OutlineResult,
};
use shed_host::search;

use crate::cx::{Cx, On};

pub const ON: On = On::Link;

#[derive(Subcommand)]
pub enum Args {
    Grep(GrepArgs),
    Find(FindArgs),
    Outline { file: PathBuf },
}

#[derive(clap::Args)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "one flag per grep option, as on the wire"
)]
pub struct GrepArgs {
    #[arg(short = 'F', long)]
    fixed: bool,
    #[arg(short, long)]
    ignore_case: bool,
    #[arg(short, long)]
    word: bool,
    #[arg(long)]
    count: bool,
    #[arg(long)]
    hidden: bool,
    #[arg(short, long, value_name = "G")]
    glob: Vec<String>,
    pattern: String,
    path: Option<PathBuf>,
}

#[derive(clap::Args)]
pub struct FindArgs {
    #[arg(long, value_name = "N")]
    top: Option<usize>,
    #[arg(long)]
    hidden: bool,
    #[arg(short, long, value_name = "G")]
    glob: Vec<String>,
    words: String,
    path: Option<PathBuf>,
}

pub fn run(cx: &Cx<'_>, args: Args) -> anyhow::Result<()> {
    let server = &cx.server;
    let file = match args {
        Args::Grep(args) => return grep(cx, args),
        Args::Find(args) => return find(cx, args),
        Args::Outline { file } => file,
    };
    let params = OutlineParams {
        path: server.resolve(file.clone())?,
        machine: server.machine(),
    };
    let found: OutlineResult = server.connect(None)?.call(Method::CodeOutline, &params)?;
    cx.print(&found, || {
        let path = file.display().to_string();
        search::text::outline(&OutlineResult {
            path,
            ..found.clone()
        })
    })
}

fn grep(cx: &Cx<'_>, a: GrepArgs) -> anyhow::Result<()> {
    let server = &cx.server;
    let params = GrepParams {
        root: server.resolve(a.path.unwrap_or_else(|| PathBuf::from(".")))?,
        pattern: a.pattern,
        fixed: a.fixed,
        ignore_case: a.ignore_case,
        word: a.word,
        count: a.count,
        hidden: a.hidden,
        glob: a.glob,
        machine: server.machine(),
    };
    let found: GrepResult = server.connect(None)?.call(Method::CodeGrep, &params)?;
    cx.print(&found, || search::text::grep(&found))
}

fn find(cx: &Cx<'_>, a: FindArgs) -> anyhow::Result<()> {
    let server = &cx.server;
    let params = FindParams {
        root: server.resolve(a.path.unwrap_or_else(|| PathBuf::from(".")))?,
        query: a.words,
        top: a.top,
        hidden: a.hidden,
        glob: a.glob,
        machine: server.machine(),
    };
    let found: FindResult = server.connect(None)?.call(Method::CodeFind, &params)?;
    cx.print(&found, || search::text::find(&found))
}
