use std::collections::BTreeMap;
use std::io::ErrorKind;
use std::path::PathBuf;
use std::time::Duration;

use serde_json::Value;
use shed_core::runner::sync::run_timeout;

use crate::error::CloudError;
use crate::provider::{CreateOrder, Provider, SpawnSpec, TunnelSpec, tail};

const QUICK: Duration = Duration::from_secs(30);
const CREATE: Duration = Duration::from_mins(7);
const DELETE: Duration = Duration::from_mins(2);
const EXEC_GRACE: Duration = Duration::from_secs(30);
const PREFLIGHT: [&str; 1] =
    ["! boat list --all --no-update >/dev/null 2>&1 || refuse \"a Boat login\""];

/// Boat CLI compute provider (`--no-env`, zero Boat AI-proxy lock-in).
#[derive(Clone, Debug)]
pub struct Boat {
    pub bin: PathBuf,
    pub api_key: Option<String>,
}

impl Boat {
    /// Creates a Boat provider using `bin` and an optional API key.
    #[must_use]
    pub fn new(bin: PathBuf, api_key: Option<String>) -> Self {
        Self { bin, api_key }
    }

    fn call(&self, args: &[&str], limit: Duration) -> Result<(bool, String, String), CloudError> {
        let mut full = Vec::with_capacity(args.len() + 1);
        full.push("--json");
        full.extend_from_slice(args);
        let mut envs: Vec<(&str, &str)> = vec![("BOAT_NO_UPDATE", "1")];
        if let Some(key) = self.api_key.as_deref() {
            envs.push(("BOAT_API_KEY", key));
        }
        let out = run_timeout(&self.bin, &full, None, &envs, limit).map_err(|e| {
            let message = e.to_string();
            match e.kind() {
                ErrorKind::NotFound | ErrorKind::PermissionDenied => CloudError::NotRun {
                    program: self.bin.display().to_string(),
                    message,
                },
                _ => CloudError::CommandFailed {
                    command: format!("boat {}", verb(args)),
                    message,
                },
            }
        })?;
        let stdout = String::from_utf8_lossy(&out.stdout).into_owned();
        let stderr = String::from_utf8_lossy(&out.stderr).into_owned();
        Ok((out.status.success(), stdout, stderr))
    }

    fn ask(&self, args: &[&str], limit: Duration) -> Result<Value, CloudError> {
        let (ok, stdout, stderr) = self.call(args, limit)?;
        if !ok {
            return Err(refusal(args, &stdout, &stderr));
        }
        last_json(&stdout).ok_or_else(|| CloudError::CommandFailed {
            command: format!("boat {}", verb(args)),
            message: "printed no JSON".to_owned(),
        })
    }

    fn base_env(&self) -> BTreeMap<String, String> {
        let mut env = BTreeMap::from([("BOAT_NO_UPDATE".to_owned(), "1".to_owned())]);
        if let Some(key) = &self.api_key {
            env.insert("BOAT_API_KEY".to_owned(), key.clone());
        }
        env
    }
}

impl Provider for Boat {
    fn name(&self) -> &'static str {
        "boat"
    }

    fn preflight_checks(&self) -> &[&str] {
        &PREFLIGHT
    }

    fn create(&self, order: &CreateOrder<'_>) -> Result<String, CloudError> {
        let ttl = order.ttl.as_secs().to_string();
        let args = [
            "new",
            "--no-env",
            "--no-snapshots",
            "--ttl",
            &ttl,
            "--type",
            order.size,
            "--name",
            order.name,
            "--label",
            order.label,
        ];
        let made = self.ask(&args, CREATE)?;
        text_at(&made, "/id").ok_or_else(|| CloudError::CommandFailed {
            command: "boat new".to_owned(),
            message: "gave no machine id".to_owned(),
        })
    }

    fn exec(&self, id: &str, script: &str, timeout: Duration) -> Result<(i32, String), CloudError> {
        let secs = timeout.as_secs().to_string();
        let args = ["exec", id, "--timeout", &secs, "--", "bash", "-lc", script];
        let (_, stdout, stderr) = self.call(&args, self.exec_limit(timeout))?;
        let Some(answer) = last_json(&stdout).filter(|v| v.get("exitCode").is_some()) else {
            return Err(refusal(&args, &stdout, &stderr));
        };
        let code = answer
            .get("exitCode")
            .and_then(Value::as_i64)
            .and_then(|c| i32::try_from(c).ok())
            .ok_or_else(|| CloudError::CommandFailed {
                command: "boat exec".to_owned(),
                message: "command was cut off".to_owned(),
            })?;
        let said = text_at(&answer, "/stdout").unwrap_or_default();
        Ok((code, said))
    }

    fn exec_limit(&self, timeout: Duration) -> Duration {
        timeout.saturating_add(EXEC_GRACE)
    }

    fn scp(&self, from: &str, to: &str, timeout: Duration) -> Result<(), CloudError> {
        let args = ["scp", from, to];
        let (ok, stdout, stderr) = self.call(&args, timeout)?;
        if !ok {
            return Err(refusal(&args, &stdout, &stderr));
        }
        Ok(())
    }

    fn delete(&self, id: &str) -> Result<(), CloudError> {
        let args = ["delete", id, "--yes"];
        let (ok, stdout, stderr) = self.call(&args, DELETE)?;
        if ok {
            return Ok(());
        }
        let err = refusal(&args, &stdout, &stderr);
        if err.is_not_found() { Ok(()) } else { Err(err) }
    }

    fn exists(&self, id: &str) -> Result<bool, CloudError> {
        match self.ask(&["info", id], QUICK) {
            Ok(_) => Ok(true),
            Err(e) if e.is_not_found() => Ok(false),
            Err(e) => Err(e),
        }
    }

    fn list_labelled(&self, label: &str) -> Result<Vec<String>, CloudError> {
        let answer = self.ask(&["list", "--label", label], QUICK)?;
        if answer.pointer("/pageInfo/hasMore") != Some(&Value::Bool(false)) {
            return Err(CloudError::Other(
                "provider cut its machine list short".to_owned(),
            ));
        }
        let all = answer
            .get("sandboxes")
            .and_then(Value::as_array)
            .ok_or_else(|| {
                CloudError::Other("provider list returned no sandboxes array".to_owned())
            })?;
        all.iter()
            .map(|one| {
                text_at(one, "/id").ok_or_else(|| {
                    CloudError::Other("provider listed a machine without an id".to_owned())
                })
            })
            .collect()
    }

    fn ssh_command(&self, id: &str, script: &str) -> Result<SpawnSpec, CloudError> {
        Ok((
            self.bin.to_string_lossy().into_owned(),
            vec!["ssh".to_owned(), id.to_owned(), script.to_owned()],
            self.base_env(),
        ))
    }

    fn tunnel_command(&self, spec: &TunnelSpec<'_>) -> SpawnSpec {
        let port = spec.port.to_string();
        let args = [
            "forward",
            spec.id,
            "--reverse",
            "--local",
            &port,
            "--remote",
            &port,
        ];
        (
            self.bin.to_string_lossy().into_owned(),
            args.map(str::to_owned).to_vec(),
            self.base_env(),
        )
    }
}

fn verb<'a>(args: &[&'a str]) -> &'a str {
    args.first().copied().unwrap_or_default()
}

fn text_at(value: &Value, pointer: &str) -> Option<String> {
    Some(value.pointer(pointer)?.as_str()?.to_owned())
}

fn last_json(out: &str) -> Option<Value> {
    let line = out
        .lines()
        .rev()
        .find(|l| l.trim_start().starts_with('{'))?;
    serde_json::from_str(line).ok()
}

fn refusal(args: &[&str], stdout: &str, stderr: &str) -> CloudError {
    let answer = last_json(stderr).or_else(|| last_json(stdout));
    let field = |name: &str| answer.as_ref().and_then(|v| text_at(v, name));
    let raw = if stderr.trim().is_empty() {
        stdout
    } else {
        stderr
    };
    CloudError::Refusal {
        provider: "boat".to_owned(),
        command: verb(args).to_owned(),
        code: field("/code"),
        message: field("/error").unwrap_or_else(|| tail(raw)),
    }
}
