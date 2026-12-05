use super::Ask;
use serde::Deserialize;
use std::collections::BTreeMap;
use std::io;
use std::path::{Path, PathBuf};
use std::time::Duration;

#[derive(Default)]
pub(crate) struct Judge {
    pub(crate) cmd: Vec<String>,
    pub(crate) secs: Option<u64>,
    pub(crate) labels: BTreeMap<String, String>,
    pub(crate) name: String,
    pub(crate) cwd: PathBuf,
}

#[derive(Deserialize)]
pub(super) struct Verdict {
    pub(super) decision: Decision,
    #[serde(default)]
    pub(super) reason: String,
}

#[derive(Deserialize, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub(super) enum Decision {
    Allow,
    Deny,
}

impl Judge {
    pub(super) fn of(run: &shed_proto::RunParams, name: &str, cwd: &Path) -> Self {
        Self {
            cmd: run.judge.clone(),
            secs: run.judge_secs,
            labels: run.labels.clone(),
            name: name.to_owned(),
            cwd: cwd.to_owned(),
        }
    }

    pub(super) async fn verdict(&self, ask: &Ask) -> Verdict {
        self.run(ask).await.unwrap_or_else(|reason| Verdict {
            decision: Decision::Deny,
            reason,
        })
    }

    async fn run(&self, ask: &Ask) -> Result<Verdict, String> {
        let request = serde_json::json!({"name": self.name, "labels": self.labels, "cwd": self.cwd,
            "tool_call": ask.call, "options": ask.options});
        let secs = self.secs.unwrap_or(30);
        let timeout = Duration::from_secs(secs);
        let env = BTreeMap::new();
        let ran = shed_core::runner::exec(
            &self.cmd,
            &self.cwd,
            &env,
            request.to_string().into_bytes(),
            timeout,
            1 << 16,
        );
        let (status, out, _) = ran.await.map_err(|e| match e.kind() {
            io::ErrorKind::TimedOut => format!("the judge took over {secs} s"),
            _ => format!("the judge did not run: {e}"),
        })?;
        if !status.success() {
            return Err(format!("the judge failed: {status}"));
        }
        serde_json::from_slice(&out)
            .map_err(|e| format!("the judge's answer is not a verdict: {e}"))
    }
}
