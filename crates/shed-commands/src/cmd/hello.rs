use shed_client::Conn;
use shed_host::Paths;

use crate::cx::{Cx, On, exit};
use crate::out;

pub const ON: On = On::No;

#[derive(clap::Args)]
pub struct Args {}

pub fn run(cx: &Cx<'_>, _: Args) -> anyhow::Result<()> {
    out::line(format_args!("shed {}", shed_host::proto::long_version()));
    let Some(why) = other_build(cx.paths) else {
        return Ok(());
    };
    out::err(why);
    exit(1)
}

fn other_build(paths: &Paths) -> Option<String> {
    let server = match Conn::connect(&paths.socket) {
        Ok(client) => client.server().clone(),
        Err(e @ shed_client::Error::Version { .. }) => return Some(e.to_string()),
        Err(_) => return None,
    };
    let ours = shed_host::proto::build();
    let theirs = server.label();
    (server.build != ours)
        .then(|| format!("shed serve runs build {theirs}, this is {ours}; restart shed serve"))
}
