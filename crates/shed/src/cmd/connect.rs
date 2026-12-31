use std::os::unix::net::UnixStream;

use anyhow::{Context as _, bail};

use crate::cx::{Cx, On};

pub const ON: On = On::No;

#[derive(clap::Args)]
pub struct Args {
    #[arg(long)]
    autostart: bool,
}

pub fn run(cx: &Cx<'_>, Args { autostart }: Args) -> anyhow::Result<()> {
    let paths = cx.paths;
    if UnixStream::connect(&paths.socket).is_err() {
        if !autostart {
            bail!(
                "no shed server on {}; start one with `shed serve --detach`",
                paths.socket.display()
            );
        }
        cx.server.connect(Some(true))?;
    }
    shed_host::relay::relay(&paths.socket).context("shed connect")
}
