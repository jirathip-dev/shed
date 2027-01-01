use shed_client::Error;
use shed_host::proto::{build, long_version};

use crate::service::{Checks, Row};

pub(super) fn rows(cx: &Checks<'_>) -> Vec<Row> {
    let version = match &cx.server {
        Ok(c) if c.server().build == build() => Ok(format!("shed {}", long_version())),
        Ok(c) => Err(format!(
            "binary {}, server {}; fix: shed install",
            build(),
            c.server().label()
        )),
        Err(e @ Error::Version { .. }) => Err(format!("{e}; fix: shed install")),
        Err(_) => Err("no server to ask".into()),
    };
    vec![Row::of("version", version)]
}
