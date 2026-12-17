mod probe;

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::proto::{ModelsParams, SeenModels};

pub(crate) use probe::daily;

#[derive(Serialize, Deserialize)]
struct Kept {
    agent: String,
    account: String,
    models: Vec<[String; 2]>,
    seen: u64,
}

fn file(state: &Path) -> PathBuf {
    state.with_file_name("models.json")
}

fn load(state: &Path) -> Vec<Kept> {
    let bytes = fs::read(file(state)).unwrap_or_default();
    serde_json::from_slice(&bytes).unwrap_or_default()
}

pub(crate) fn record(
    state: &Path,
    (agent, account): (&str, &str),
    models: &[[String; 2]],
    seen: u64,
) -> io::Result<()> {
    let mut all = load(state);
    all.retain(|k| (k.agent.as_str(), k.account.as_str()) != (agent, account));
    all.push(Kept {
        agent: agent.to_owned(),
        account: account.to_owned(),
        models: models.to_vec(),
        seen,
    });
    all.sort_by(|a, b| (&a.agent, &a.account).cmp(&(&b.agent, &b.account)));
    let path = file(state);
    let tmp = path.with_extension("json.tmp");
    fs::write(&tmp, serde_json::to_vec_pretty(&all)?)?;
    fs::rename(&tmp, &path)
}

pub(crate) fn listed(
    state: &Path,
    (agent, account): (&str, &str),
    model: &str,
) -> Result<(), String> {
    let kept = load(state).into_iter();
    let mut on = kept.filter(|k| (k.agent.as_str(), k.account.as_str()) == (agent, account));
    let Some(seen) = on.next() else {
        return Ok(());
    };
    let ids: Vec<String> = seen.models.into_iter().map(|[id, _]| id).collect();
    if ids.iter().any(|id| id == model) {
        return Ok(());
    }
    let ids = ids.join(", ");
    Err(format!(
        "{agent} lists no model {model} for account {account}; it lists {ids}"
    ))
}

pub(crate) fn ls(state: &Path, p: &ModelsParams, now_ms: u64) -> Vec<SeenModels> {
    let shown = load(state).into_iter().map(|k| SeenModels {
        age_secs: now_ms.saturating_sub(k.seen) / 1000,
        agent: k.agent,
        account: k.account,
        models: k.models,
        seen: k.seen,
    });
    shown.filter(|s| p.keeps(s)).collect()
}

#[cfg(test)]
mod tests;
