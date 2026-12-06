use std::path::Path;

use shed_proto::{Provider, Usage};

use super::{command, run};

pub(super) async fn usage(provider: &Provider, folder: Option<&Path>, now: u64) -> Option<Usage> {
    let probe = provider.usage.as_ref()?;
    let (_, out, _) = run(&command(
        provider,
        folder,
        &probe.command,
        &probe.env,
        &probe.unset,
    ))
    .await;
    provider.read_usage(&out, now)
}
