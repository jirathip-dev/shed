use std::path::Path;

use shed_proto::{Provider, Usage};

use super::{command, run};

const WHY: &str = "usage:";

pub(super) async fn usage(
    provider: &Provider,
    folder: Option<&Path>,
    now: u64,
) -> Option<Result<Usage, String>> {
    let probe = provider.usage.as_ref()?;
    let ran = run(&command(
        provider,
        folder,
        &probe.command,
        &probe.env,
        &probe.unset,
    ))
    .await;
    let out = match ran {
        Ok((_, out, _)) => out,
        Err(e) => return Some(Err(format!("{WHY} {e}"))),
    };
    Some(provider.read_usage(&out, now).ok_or_else(|| {
        let why = out.lines().map(str::trim).find(|l| l.starts_with(WHY));
        why.unwrap_or("usage: not read").to_owned()
    }))
}

pub(super) fn with_why(line: &str, why: Option<&str>) -> String {
    let line = line.split(" · usage:").next().unwrap_or(line);
    why.map_or_else(|| line.to_owned(), |w| format!("{line} · {w}"))
}
