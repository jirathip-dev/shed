use std::path::Path;

use serde::Deserialize;

use super::terminal::parsed;
use super::update::read;

#[derive(Deserialize)]
struct File {
    sessions: Option<Sessions>,
    usage: Option<Sessions>,
    models: Option<Models>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Models {
    probe: Option<bool>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Sessions {
    keep_days: Option<u64>,
}

/// How long a session record is kept after its last turn, in seconds: `keep_days` of `[sessions]` in `config`, else `$SHED_SESSIONS_KEEP` days, else 30.
#[must_use]
pub fn sessions_keep(config: &Path) -> u64 {
    let file = read::<File>(config).ok();
    let set = file.and_then(|f| f.sessions?.keep_days);
    let days = set.or_else(|| parsed("SHED_SESSIONS_KEEP"));
    days.unwrap_or(30).saturating_mul(86_400)
}

#[must_use]
pub fn usage_keep_days(config: &Path) -> u64 {
    let file = read::<File>(config).ok();
    file.and_then(|f| f.usage?.keep_days).unwrap_or(90)
}

#[must_use]
pub fn models_probe(config: &Path) -> bool {
    let file = read::<File>(config).ok();
    file.and_then(|f| f.models?.probe).unwrap_or(true)
}

/// How many of an agent's last sessions `agents` takes medians over: `$SHED_MEDIAN_OF`, else 20.
#[must_use]
pub fn median_of() -> usize {
    parsed("SHED_MEDIAN_OF").unwrap_or(20)
}

/// How many spare ACP sessions `run --warm` keeps ready across recipes: `$SHED_WARM_MAX`, else 2.
#[must_use]
pub fn warm_max() -> usize {
    parsed("SHED_WARM_MAX").unwrap_or(2)
}

/// How long an untaken spare session lives: `$SHED_WARM_IDLE` seconds, else 600.
#[must_use]
pub fn warm_idle() -> std::time::Duration {
    std::time::Duration::from_secs(parsed("SHED_WARM_IDLE").unwrap_or(600))
}
