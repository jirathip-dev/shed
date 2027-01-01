use std::time::Duration;

use anyhow::Context as _;

use crate::cx::{Cx, On, Serving, serve_detached};
use crate::out;

pub const ON: On = On::No;

#[derive(clap::Args)]
pub struct Args {
    #[arg(long)]
    detach: bool,
    #[arg(long, value_name = "S", default_value_t = 2.0)]
    sample: f64,
    #[arg(long, hide = true)]
    inherit: bool,
    #[arg(long, hide = true)]
    preflight: bool,
}

pub fn run(cx: &Cx<'_>, Args { detach, sample, inherit, preflight }: Args) -> anyhow::Result<()> {
    let (paths, dir) = (cx.paths, cx.dir);
    if preflight {
        out::line((cx.serve.preflight)(paths)?);
        return Ok(());
    }
    if detach {
        return serve_detached(paths, dir, Some(sample));
    }
    let every = Duration::try_from_secs_f64(sample)
        .ok()
        .filter(|d| !d.is_zero())
        .context("--sample must be a positive number of seconds")?;
    if !inherit {
        out::banner();
    }
    (cx.serve.run)(&Serving {
        paths,
        dir,
        sample,
        every,
        inherit,
    })
}
