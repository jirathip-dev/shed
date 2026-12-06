use crate::registry::Registry;
use shed_proto::{ErrorCode, RpcError, RunParams};

fn valid_name(name: &str) -> bool {
    !name.is_empty()
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'))
}

impl Registry {
    pub(super) fn parent(&self, p: &mut RunParams) -> Result<(), RpcError> {
        if let Some(parent) = &mut p.parent {
            parent.name = self.named(&parent.name);
        }
        if let Some(parent) = p.parent.as_ref().map(|p| &p.name) {
            let gone = |_| {
                RpcError::new(
                    ErrorCode::NoSuchTerminal,
                    format!("parent {parent} is not running"),
                )
            };
            self.live(parent).map_err(gone)?;
        }
        Ok(())
    }

    pub(super) fn new_name(&self, name: Option<String>) -> Result<String, RpcError> {
        match name {
            Some(name) if !valid_name(&name) => Err(RpcError::new(
                ErrorCode::InvalidParams,
                "name must match [A-Za-z0-9._-]+",
            )),
            Some(name) if self.entries.contains_key(&name) => {
                Err(RpcError::new(ErrorCode::NameTaken, name))
            }
            Some(name) => Ok(name),
            None => Ok((1..=self.entries.len() + 1)
                .map(|n| format!("t{n}"))
                .find(|n| !self.entries.contains_key(n))
                .unwrap_or_default()),
        }
    }
}
