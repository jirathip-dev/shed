use std::collections::BTreeMap;
use std::time::Duration;

use crate::error::CloudError;

/// Parameters for creating a throwaway cloud VM.
pub struct CreateOrder<'a> {
    pub name: &'a str,
    pub label: &'a str,
    pub size: &'a str,
    pub ttl: Duration,
}

/// A reverse tunnel: `port` on the VM's loopback reaches the same port on this host's.
pub struct TunnelSpec<'a> {
    pub id: &'a str,
    pub port: u16,
}

/// Command tuple (`program`, `args`, `env`) spawned via `shed_core::runner::piped`.
pub type SpawnSpec = (String, Vec<String>, BTreeMap<String, String>);

/// Pluggable compute backend for throwaway cloud VMs.
pub trait Provider: Send + Sync {
    fn name(&self) -> &'static str;
    fn create(&self, order: &CreateOrder<'_>) -> Result<String, CloudError>;
    fn exec(&self, id: &str, script: &str, timeout: Duration) -> Result<(i32, String), CloudError>;
    fn scp(&self, from: &str, to: &str, timeout: Duration) -> Result<(), CloudError>;
    fn delete(&self, id: &str) -> Result<(), CloudError>;
    fn exists(&self, id: &str) -> Result<bool, CloudError>;
    fn list_labelled(&self, label: &str) -> Result<Vec<String>, CloudError>;
    fn ssh_command(&self, id: &str, script: &str) -> Result<SpawnSpec, CloudError>;
    fn tunnel_command(&self, spec: &TunnelSpec<'_>) -> SpawnSpec;

    fn preflight_checks(&self) -> &[&str] {
        &[]
    }

    fn exec_limit(&self, timeout: Duration) -> Duration {
        timeout
    }

    fn exec_ok(
        &self,
        id: &str,
        script: &str,
        timeout: Duration,
        what: &str,
    ) -> Result<String, CloudError> {
        let (code, stdout) = self.exec(id, script, timeout)?;
        if code != 0 {
            return Err(CloudError::CommandFailed {
                command: what.to_owned(),
                message: format!("exited {code}: {}", tail(&stdout)),
            });
        }
        Ok(stdout)
    }
}

impl Provider for Box<dyn Provider> {
    fn name(&self) -> &'static str {
        (**self).name()
    }

    fn create(&self, order: &CreateOrder<'_>) -> Result<String, CloudError> {
        (**self).create(order)
    }

    fn exec(&self, id: &str, script: &str, timeout: Duration) -> Result<(i32, String), CloudError> {
        (**self).exec(id, script, timeout)
    }

    fn scp(&self, from: &str, to: &str, timeout: Duration) -> Result<(), CloudError> {
        (**self).scp(from, to, timeout)
    }

    fn delete(&self, id: &str) -> Result<(), CloudError> {
        (**self).delete(id)
    }

    fn exists(&self, id: &str) -> Result<bool, CloudError> {
        (**self).exists(id)
    }

    fn list_labelled(&self, label: &str) -> Result<Vec<String>, CloudError> {
        (**self).list_labelled(label)
    }

    fn ssh_command(&self, id: &str, script: &str) -> Result<SpawnSpec, CloudError> {
        (**self).ssh_command(id, script)
    }

    fn tunnel_command(&self, spec: &TunnelSpec<'_>) -> SpawnSpec {
        (**self).tunnel_command(spec)
    }

    fn preflight_checks(&self) -> &[&str] {
        (**self).preflight_checks()
    }

    fn exec_limit(&self, timeout: Duration) -> Duration {
        (**self).exec_limit(timeout)
    }
}

pub(crate) fn tail(text: &str) -> String {
    let trimmed = text.trim();
    let skip = trimmed.chars().count().saturating_sub(300);
    trimmed.chars().skip(skip).collect()
}
